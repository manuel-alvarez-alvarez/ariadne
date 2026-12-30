import { Tabs as TabsPrimitive } from "@base-ui/react/tabs"
import { cva, type VariantProps } from "class-variance-authority"
import { type ReactNode, useRef } from "react"

import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { cn } from "@/lib/format"

function Tabs({ className, orientation = "horizontal", ...props }: TabsPrimitive.Root.Props) {
  return (
    <TabsPrimitive.Root
      data-slot="tabs"
      orientation={orientation}
      data-orientation={orientation}
      className={cn("group/tabs flex gap-2 data-horizontal:flex-col", className)}
      {...props}
    />
  )
}

const tabsListVariants = cva(
  "group/tabs-list inline-flex w-fit items-center justify-center rounded-lg p-[3px] text-muted-foreground group-data-horizontal/tabs:h-8 group-data-vertical/tabs:h-fit group-data-vertical/tabs:flex-col data-[variant=line]:rounded-none",
  {
    variants: {
      variant: {
        default: "bg-muted",
        line: "gap-1 bg-transparent",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  },
)

function TabsList({
  className,
  variant = "default",
  ...props
}: TabsPrimitive.List.Props & VariantProps<typeof tabsListVariants>) {
  return (
    <TabsPrimitive.List
      data-slot="tabs-list"
      data-variant={variant}
      className={cn(tabsListVariants({ variant }), className)}
      {...props}
    />
  )
}

/** A pane narrower than this (the `pane` container of `PaneBody`) hides the word. */
const NARROW_PANE = "@max-[26rem]/pane:sr-only"

/**
 * One tab: an icon, its word, and whatever else the tab carries (a count)
 * as children.
 *
 * In a narrow pane the word leaves the layout but stays in the accessibility
 * tree, so the tab shows its icon and its count and its name is still the
 * word. The word is then the tooltip, which opens only while the word is
 * hidden. A tab outside a pane never narrows.
 */
function TabsTrigger({
  className,
  icon,
  label,
  children,
  ...props
}: Omit<TabsPrimitive.Tab.Props, "children"> & {
  icon: ReactNode
  label: string
  children?: ReactNode
}) {
  const word = useRef<HTMLSpanElement>(null)
  return (
    <Tooltip
      onOpenChange={(open, details) => {
        if (open && (word.current?.getBoundingClientRect().width ?? 0) > 1) details.cancel()
      }}
    >
      <TabsPrimitive.Tab
        render={<TooltipTrigger />}
        data-slot="tabs-trigger"
        aria-label={label}
        className={cn(
          "relative inline-flex h-[calc(100%-1px)] flex-1 items-center justify-center gap-1.5 rounded-md border border-transparent px-1.5 py-0.5 text-sm font-medium whitespace-nowrap text-foreground/60 transition-all group-data-vertical/tabs:w-full group-data-vertical/tabs:justify-start hover:text-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-1 focus-visible:outline-ring disabled:pointer-events-none disabled:opacity-50 has-data-[icon=inline-end]:pr-1 has-data-[icon=inline-start]:pl-1 aria-disabled:pointer-events-none aria-disabled:opacity-50 dark:text-muted-foreground dark:hover:text-foreground group-data-[variant=default]/tabs-list:data-active:shadow-sm group-data-[variant=line]/tabs-list:data-active:shadow-none [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
          "group-data-[variant=line]/tabs-list:bg-transparent group-data-[variant=line]/tabs-list:data-active:bg-transparent dark:group-data-[variant=line]/tabs-list:data-active:border-transparent dark:group-data-[variant=line]/tabs-list:data-active:bg-transparent",
          // Dark lifts the active tab off its track rather than tinting it: the
          // track is `--muted` (a light grey in light mode, near-black in dark),
          // and `--input` at 30% over that was a step of about two percent —
          // which is a segmented control with no segment selected. Light does the
          // same thing with white over grey and a shadow.
          "data-active:bg-background data-active:text-foreground dark:data-active:border-input dark:data-active:bg-input/70 dark:data-active:text-foreground",
          "after:absolute after:bg-foreground after:opacity-0 after:transition-opacity group-data-horizontal/tabs:after:inset-x-0 group-data-horizontal/tabs:after:bottom-[-5px] group-data-horizontal/tabs:after:h-0.5 group-data-vertical/tabs:after:inset-y-0 group-data-vertical/tabs:after:-right-1 group-data-vertical/tabs:after:w-0.5 group-data-[variant=line]/tabs-list:data-active:after:opacity-100",
          className,
        )}
        {...props}
      >
        {icon}
        <span ref={word} className={NARROW_PANE}>
          {label}
        </span>
        {children}
      </TabsPrimitive.Tab>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  )
}

function TabsContent({ className, ...props }: TabsPrimitive.Panel.Props) {
  return (
    <TabsPrimitive.Panel
      data-slot="tabs-content"
      className={cn("flex-1 text-sm outline-none", className)}
      {...props}
    />
  )
}

export { Tabs, TabsContent, TabsList, TabsTrigger }
