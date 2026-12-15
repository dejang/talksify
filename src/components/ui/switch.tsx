"use client"

import { Switch as SwitchPrimitive } from "@base-ui/react/switch"
import { cn } from "cn"
import { z } from "zod"
import {
  DynamicBooleanSchema,
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { Text } from "./text"

function Switch({
  className,
  size = "default",
  ...props
}: SwitchPrimitive.Root.Props & {
  size?: "sm" | "default"
}) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      data-size={size}
      className={cn(
        "peer group/switch relative inline-flex shrink-0 items-center rounded-lg border-[1.5px] border-input transition-colors duration-200 outline-none group-has-[:focus-visible]/field-label:ring-0 after:absolute after:-inset-x-3 after:-inset-y-2 focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 data-[size=default]:h-5 data-[size=default]:w-9.5 data-[size=sm]:h-4 data-[size=sm]:w-7.5 data-checked:border-primary data-checked:bg-primary data-disabled:cursor-not-allowed data-disabled:opacity-50",
        className
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        className="pointer-events-none block translate-x-0.5 rounded-[1.5px] bg-foreground transition-[translate,background-color] duration-300 ease-[cubic-bezier(0.16,1,0.3,1)] group-data-[size=default]/switch:h-3.25 group-data-[size=default]/switch:w-3.75 group-data-[size=sm]/switch:h-2.25 group-data-[size=sm]/switch:w-2.75 data-checked:bg-primary-foreground group-data-[size=default]/switch:data-checked:translate-x-4.5 group-data-[size=sm]/switch:data-checked:translate-x-3.5"
      />
    </SwitchPrimitive.Root>
  )
}

export { Switch }

const switchApi = {
  name: "Switch",
  schema: spec(
    z
      .object({
        value: DynamicBooleanSchema.describe(
          "REF:#/$defs/DynamicBoolean|Whether the switch is on. Bind it to a renderer-owned path under /ui/; the agent must not write to this path.",
        ).optional(),
        label: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Text shown next to the switch; clicking it toggles the switch.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifySwitch = createComponentImplementation(
  switchApi,
  ({ props }) => {
    const toggle = () => props.setValue?.(!props.value);
    return (
      <span className="inline-flex items-center gap-2 align-middle">
        <Switch
          checked={props.value}
          onCheckedChange={(checked) => props.setValue?.(checked === true)}
        />
        {props.label ? (
          <Text size="sm" onClick={toggle}>
            {props.label}
          </Text>
        ) : null}
      </span>
    );
  },
);
