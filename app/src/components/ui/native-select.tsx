import * as React from "react"
import { cn } from "@/lib/utils"

function NativeSelect({ className, ...props }: React.ComponentProps<"select">) {
  return (
    <select
      data-slot="native-select"
      className={cn(
        "h-(--control-h) w-full min-w-0 rounded-md border border-input bg-card px-2.5 py-1 text-base transition-[color,border-color,box-shadow] duration-(--dur-fast) outline-none disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50",
        "focus-visible:border-primary focus-visible:ring-3 focus-visible:ring-focus-glow",
        className
      )}
      {...props}
    />
  )
}

export { NativeSelect }
