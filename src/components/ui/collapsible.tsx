"use client"

import { Collapsible as CollapsiblePrimitive } from "@base-ui/react/collapsible"
import { z } from "zod"
import {
  ChildListSchema,
  DynamicBooleanSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { Button } from "@/components/ui/button"
import { renderChildren } from "@/a2ui/render-children"

function Collapsible({ ...props }: CollapsiblePrimitive.Root.Props) {
  return <CollapsiblePrimitive.Root data-slot="collapsible" {...props} />
}

function CollapsibleTrigger({ ...props }: CollapsiblePrimitive.Trigger.Props) {
  return (
    <CollapsiblePrimitive.Trigger data-slot="collapsible-trigger" {...props} />
  )
}

function CollapsibleContent({ ...props }: CollapsiblePrimitive.Panel.Props) {
  return (
    <CollapsiblePrimitive.Panel data-slot="collapsible-content" {...props} />
  )
}

export { Collapsible, CollapsibleTrigger, CollapsibleContent }

const collapsibleApi = {
  name: "Collapsible",
  schema: spec(
    z
      .object({
        trigger: ChildListSchema.describe(
          "REF:#/$defs/ChildList|The content rendered inside the trigger button that toggles the section, typically a Text component (do not nest a Button).",
        ),
        defaultOpen: DynamicBooleanSchema.describe(
          "REF:#/$defs/DynamicBoolean|Whether the section is expanded on first render.",
        ).optional(),
        content: ChildListSchema.describe(
          "REF:#/$defs/ChildList|The components shown while the section is expanded.",
        ),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyCollapsible = createComponentImplementation(
  collapsibleApi,
  ({ props, buildChild }) => {
    return (
      <Collapsible defaultOpen={props.defaultOpen}>
        <CollapsibleTrigger render={<Button variant="outline" />}>
          {renderChildren(props.trigger, buildChild)}
        </CollapsibleTrigger>
        <CollapsibleContent>
          {renderChildren(props.content, buildChild)}
        </CollapsibleContent>
      </Collapsible>
    );
  },
);
