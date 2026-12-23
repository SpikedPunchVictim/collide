// The document xterm draws with. xterm writes its colours and sizes as `<style>` text and `style` attributes, which the
// app's content security policy refuses (`style-src 'self'`). The same rules set through the CSSOM are allowed, so this
// document's elements set them that way and the policy stays as strict as it is.

/** `document`, with a `createElement` whose style writes go through the CSSOM. */
export function strictDocument(): Document {
  const make = Document.prototype.createElement.bind(document)
  const createElement = (tag: string) => (tag === 'style' ? sheetElement(make('template')) : styled(make(tag)))
  return new Proxy(document, {
    get(target, key) {
      if (key === 'createElement') return createElement
      const value: unknown = Reflect.get(target, key, target)
      return typeof value === 'function' ? value.bind(target) : value
    },
    set: (target, key, value) => Reflect.set(target, key, value, target),
  })
}

function styled(element: HTMLElement): HTMLElement {
  const setAttribute = element.setAttribute.bind(element)
  element.setAttribute = (name, value) => {
    if (name === 'style') element.style.cssText = value
    else setAttribute(name, value)
  }
  return element
}

/**
 * What stands for a `<style>`: its text goes to a sheet of the document, which leaves when the element is removed. It is
 * a `<template>`, which shows nothing, because the policy refuses even an empty `<style>`.
 */
function sheetElement(element: HTMLElement): HTMLElement {
  const sheet = new CSSStyleSheet()
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet]
  let text = ''
  Object.defineProperty(element, 'textContent', {
    get: () => text,
    set: (next: string) => {
      text = next
      sheet.replaceSync(next)
    },
  })
  const remove = element.remove.bind(element)
  element.remove = () => {
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter((each) => each !== sheet)
    remove()
  }
  return element
}
