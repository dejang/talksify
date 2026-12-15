import { Tabs as TabsPrimitive } from "@base-ui/react/tabs"
import { cn } from "cn"
import { z } from "zod"
import {
  ChildListSchema,
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { renderChildren } from "@/a2ui/render-children"
import { Text } from "./text"

function Tabs({
  className,
  orientation = "horizontal",
  ...props
}: TabsPrimitive.Root.Props) {
  return (
    <TabsPrimitive.Root
      data-slot="tabs"
      data-orientation={orientation}
      className={cn(
        "group/tabs flex min-w-0 gap-5 data-horizontal:flex-col",
        className
      )}
      {...props}
    />
  )
}

function TabsList({ className, children, ...props }: TabsPrimitive.List.Props) {
  return (
    <TabsPrimitive.List
      data-slot="tabs-list"
      className={cn(
        "relative inline-flex w-fit max-w-full flex-wrap items-center gap-x-6.5 text-muted-foreground group-data-vertical/tabs:flex-col group-data-vertical/tabs:items-start",
        className
      )}
      {...props}
    >
      {children}
      <TabsPrimitive.Indicator
        data-slot="tabs-indicator"
        className="absolute top-0 left-0 h-0.5 w-(--active-tab-width) translate-x-(--active-tab-left) translate-y-[calc(var(--active-tab-top)+var(--active-tab-height)-2px)] bg-primary transition-[translate,width] duration-420 ease-[cubic-bezier(0.16,1,0.3,1)] motion-reduce:transition-none"
      />
    </TabsPrimitive.List>
  )
}

function TabsTrigger({ className, ...props }: TabsPrimitive.Tab.Props) {
  return (
    <TabsPrimitive.Tab
      data-slot="tabs-trigger"
      className={cn(
        "relative inline-flex max-w-full flex-none shrink-0 items-center justify-center gap-1.5 rounded-sm pt-1 pb-2 whitespace-nowrap transition-colors duration-200 outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50 data-active:text-foreground [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className
      )}
      {...props}
    />
  )
}

function TabsContent({ className, ...props }: TabsPrimitive.Panel.Props) {
  return (
    <TabsPrimitive.Panel
      data-slot="tabs-content"
      className={cn("min-w-0 flex-1 text-sm outline-none", className)}
      {...props}
    />
  )
}

export { Tabs, TabsList, TabsTrigger, TabsContent }

const tabsApi = {
  name: "Tabs",
  schema: spec(
    z
      .object({
        items: z
          .array(
            z
              .object({
                value: z.string().describe("A stable identifier of the tab."),
                title: DynamicStringSchema.describe(
                  "REF:#/$defs/DynamicString|The text of the tab header.",
                ),
              })
              .strict(),
          )
          .describe("The tabs, in order."),
        panes: ChildListSchema.describe(
          "REF:#/$defs/ChildList|The tab contents, one component per item in the same order. The nth pane belongs to the nth tab.",
        ),
        defaultTab: z
          .string()
          .describe("The value of the tab active on first render. Defaults to the first tab.")
          .optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyTabs = createComponentImplementation(
  tabsApi,
  ({ props, buildChild }) => {
    const panes = (props.panes ?? []).slice(0, props.items.length);
    return (
      <Tabs defaultValue={props.defaultTab}>
        <TabsList>
          {props.items.map((item) => (
            <TabsTrigger key={item.value} value={item.value}>
              <Text wrapMode="none" className="truncate">
                {item.title}
              </Text>
            </TabsTrigger>
          ))}
        </TabsList>
        {panes.map((pane, index) => (
          <TabsContent key={props.items[index].value} value={props.items[index].value}>
            {renderChildren([pane], buildChild)}
          </TabsContent>
        ))}
      </Tabs>
    );
  },
);
