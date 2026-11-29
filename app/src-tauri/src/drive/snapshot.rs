//! The window as PNG bytes, for `drive.screenshot` (ts-0225-sz): WebKit's own snapshot of the webview
//! (`WKWebView takeSnapshotWithConfiguration:completionHandler:`), reached through Tauri's `with_webview` on the main
//! thread, then turned into PNG with AppKit (`NSImage` to its TIFF data, then `NSBitmapImageRep`). It needs no system
//! permission: not Screen Recording, not accessibility, and no key or mouse event of the system is sent.
//!
//! This is the one place the drive uses `unsafe`, for the calls the Objective-C bindings mark so. It builds on macOS
//! only; elsewhere a screenshot says it cannot.

#[cfg(target_os = "macos")]
use std::time::Duration;
use tauri::AppHandle;
#[cfg(target_os = "macos")]
use tauri::Manager;

/// How long WebKit is given to hand back the image.
#[cfg(target_os = "macos")]
const SNAPSHOT_WAIT: Duration = Duration::from_secs(20);

/// The main window as PNG bytes.
#[cfg(target_os = "macos")]
pub fn png_of_window(app: &AppHandle, label: &str) -> Result<Vec<u8>, String> {
    use block2::RcBlock;
    use objc2_app_kit::NSImage;
    use objc2_foundation::NSError;
    use objc2_web_kit::WKWebView;
    use std::sync::mpsc;

    let window = app
        .get_webview_window(label)
        .ok_or_else(|| "the window is not open".to_string())?;
    let (send, receive) = mpsc::channel::<Result<Vec<u8>, String>>();
    window
        .with_webview(move |platform| {
            // SAFETY: wry makes the webview of a macOS window a `WKWebView`, and `inner` is its pointer. It is valid
            // for this call, which runs on the main thread that owns it.
            let view = unsafe { &*platform.inner().cast::<WKWebView>() };
            // WebKit calls the handler once, on the main thread, and keeps its own copy of the block.
            let handler = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
                let _ = send.send(png_from(image, error));
            });
            // SAFETY: the handler's types are the method's (`NSImage`, `NSError`), and `None` is the default
            // configuration.
            unsafe { view.takeSnapshotWithConfiguration_completionHandler(None, &handler) };
        })
        .map_err(|error| format!("could not reach the webview: {error}"))?;
    receive
        .recv_timeout(SNAPSHOT_WAIT)
        .map_err(|_| format!("WebKit gave no image within {} s", SNAPSHOT_WAIT.as_secs()))?
}

/// What WebKit's handler got: an image or an error, either of which may be null.
#[cfg(target_os = "macos")]
fn png_from(
    image: *mut objc2_app_kit::NSImage,
    error: *mut objc2_foundation::NSError,
) -> Result<Vec<u8>, String> {
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSBitmapImageRepPropertyKey};
    use objc2_foundation::NSDictionary;

    // SAFETY: WebKit gives pointers that are null or point at live objects for the length of the handler.
    let Some(image) = (unsafe { image.as_ref() }) else {
        let why = unsafe { error.as_ref() }
            .map(|error| error.localizedDescription().to_string())
            .unwrap_or_else(|| "no error given".to_string());
        return Err(format!("WebKit gave no image: {why}"));
    };
    let tiff = image
        .TIFFRepresentation()
        .ok_or_else(|| "the image has no TIFF data".to_string())?;
    let bitmap = NSBitmapImageRep::imageRepWithData(&tiff)
        .ok_or_else(|| "the image's data is not a bitmap".to_string())?;
    let properties: objc2::rc::Retained<NSDictionary<NSBitmapImageRepPropertyKey, AnyObject>> =
        NSDictionary::new();
    // SAFETY: `properties` is empty, so its generic types are never read.
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &properties)
    }
    .ok_or_else(|| "AppKit made no PNG from the image".to_string())?;
    Ok(png.to_vec())
}

/// There is no WebKit snapshot off macOS.
#[cfg(not(target_os = "macos"))]
pub fn png_of_window(_app: &AppHandle, _label: &str) -> Result<Vec<u8>, String> {
    Err("a screenshot needs macOS: it is WebKit's own snapshot".to_string())
}
