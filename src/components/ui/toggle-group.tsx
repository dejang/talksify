"use client"

import * as React from "react"
import { Toggle as TogglePrimitive } from "@base-ui/react/toggle"
import { ToggleGroup as ToggleGroupPrimitive } from "@base-ui/react/toggle-group"
import { type VariantProps } from "class-variance-authority"
import { cn } from "cn"
import { z } from "zod"
import {
  ActionSchema,
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"

import { toggleVariants } from "@/components/ui/toggle"
import { Text } from "./text"

const ToggleGroupContext = React.createContext<
  VariantProps<typeof toggleVariants> & {
    spacing?: number
    orientation?: "horizontal" | "vertical"
  }
>({
  size: "default",
  variant: "default",
  spacing: 0,
  orientation: "horizontal",
})

function ToggleGroup({
  className,
  variant,
  size,
  spacing = 0,
  orientation = "horizontal",
  children,
  ...props
}: ToggleGroupPrimitive.Props &
  VariantProps<typeof toggleVariants> & {
    spacing?: number
    orientation?: "horizontal" | "vertical"
  }) {
  return (
    <ToggleGroupPrimitive
      data-slot="toggle-group"
      data-variant={variant}
      data-size={size}
      data-spacing={spacing}
      data-orientation={orientation}
      style={{ "--gap": spacing } as React.CSSProperties}
      className={cn(
        "group/toggle-group flex w-fit flex-row items-center gap-[--spacing(var(--gap))] data-[spacing=0]:overflow-hidden data-[spacing=0]:rounded-lg data-[spacing=0]:border data-[spacing=0]:border-input data-vertical:flex-col data-vertical:items-stretch",
        className
      )}
      {...props}
    >
      <ToggleGroupContext.Provider
        value={{ variant, size, spacing, orientation }}
      >
        {children}
      </ToggleGroupContext.Provider>
    </ToggleGroupPrimitive>
  )
}

function ToggleGroupItem({
  className,
  children,
  variant = "default",
  size = "default",
  ...props
}: TogglePrimitive.Props & VariantProps<typeof toggleVariants>) {
  const context = React.useContext(ToggleGroupContext)

  return (
    <TogglePrimitive
      data-slot="toggle-group-item"
      data-variant={context.variant || variant}
      data-size={context.size || size}
      data-spacing={context.spacing}
      className={cn(
        "shrink-0 group-data-[spacing=0]/toggle-group:rounded-none group-data-[spacing=0]/toggle-group:border-0 group-data-[spacing=0]/toggle-group:px-4 group-data-[spacing=0]/toggle-group:focus-visible:ring-inset",
        toggleVariants({
          variant: context.variant || variant,
          size: context.size || size,
        }),
        className
      )}
      {...props}
    >
      {children}
    </TogglePrimitive>
  )
}

export { ToggleGroup, ToggleGroupItem }

const talksifyToggleGroupApi = {
  name: "ToggleGroup",
  schema: spec(
    z
      .object({
        options: z
          .array(
            z
              .object({
                label: DynamicStringSchema.describe(
                  "REF:#/$defs/DynamicString|Button label shown to the user.",
                ),
                value: z.string().describe("Stable identifier for this option."),
              })
              .strict(),
          )
          .describe("Toggle options in order."),
        value: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Currently selected option value. Bind it to a renderer-owned path under /ui/; the agent must not write to this path.",
        ).optional(),
        variant: z
          .enum(["default", "outline"])
          .describe("Visual style of the toggle group.")
          .optional(),
        size: z
          .enum(["default", "sm", "lg"])
          .describe("Size of the toggle buttons.")
          .optional(),
        onChange: ActionSchema.describe(
          "REF:#/$defs/Action|Dispatched when the user selects a different option.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyToggleGroup = createComponentImplementation(
  talksifyToggleGroupApi,
  ({ props }) => {
    const options = (Array.isArray(props.options)
      ? props.options
      : []) as { label: string; value: string }[];
    const [localValue, setLocalValue] = React.useState("");
    const currentValue = props.value ?? localValue;
    return (
      <ToggleGroup
        variant={props.variant}
        size={props.size}
        value={currentValue ? [currentValue] : []}
        onValueChange={(next) => {
          const selected = next[0] ?? "";
          setLocalValue(selected);
          props.setValue?.(selected);
          void props.onChange?.();
        }}
      >
        {options.map((opt) => (
          <ToggleGroupItem key={opt.value} value={opt.value}>
            <Text size="sm">{opt.label}</Text>
          </ToggleGroupItem>
        ))}
      </ToggleGroup>
    );
  },
);
