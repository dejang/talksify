"use client"

import { Radio as RadioPrimitive } from "@base-ui/react/radio"
import { RadioGroup as RadioGroupPrimitive } from "@base-ui/react/radio-group"
import { cn } from "cn"
import { z } from "zod"
import {
  ActionSchema,
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { Text } from "./text"

function RadioGroup({ className, ...props }: RadioGroupPrimitive.Props) {
  return (
    <RadioGroupPrimitive
      data-slot="radio-group"
      className={cn("grid w-full gap-2", className)}
      {...props}
    />
  )
}

function RadioGroupItem({ className, ...props }: RadioPrimitive.Root.Props) {
  return (
    <RadioPrimitive.Root
      data-slot="radio-group-item"
      className={cn(
        "group/radio-group-item peer relative flex aspect-square size-4.5 shrink-0 rounded-full border-[1.5px] border-input outline-none group-has-[:focus-visible]/field-label:ring-0 group-has-[:focus-visible]/field-label:not-data-checked:border-input after:absolute after:-inset-x-3 after:-inset-y-2 focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 aria-invalid:aria-checked:border-primary data-checked:border-primary data-checked:bg-primary data-checked:text-primary-foreground group-has-[:focus-visible]/field-label:data-checked:border-primary",
        className
      )}
      {...props}
    >
      <RadioPrimitive.Indicator
        data-slot="radio-group-indicator"
        className="flex size-full items-center justify-center"
      >
        <span className="absolute top-1/2 left-1/2 size-2 -translate-x-1/2 -translate-y-1/2 rounded-full bg-primary-foreground" />
      </RadioPrimitive.Indicator>
    </RadioPrimitive.Root>
  )
}

export { RadioGroup, RadioGroupItem }

const radioGroupOptionSchema = z
  .object({
    label: DynamicStringSchema.describe(
      "REF:#/$defs/DynamicString|The option label shown to the user.",
    ),
    value: z.string().describe("The identifier of the option."),
  })
  .strict()

const radioGroupApi = {
  name: "RadioGroup",
  schema: spec(
    z
      .object({
        options: z
          .array(radioGroupOptionSchema)
          .describe(
            "The selectable options. Each label may be a literal or a data-model path binding.",
          ),
        value: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|The value of the selected option. Bind it to a renderer-owned path under /ui/; the agent must not write to this path. Other components react to the selection by binding to it.",
        ).optional(),
        onChange: ActionSchema.describe(
          "REF:#/$defs/Action|Dispatched when the user selects a different option.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyRadioGroup = createComponentImplementation(
  radioGroupApi,
  ({ props }) => {
    const options = (Array.isArray(props.options)
      ? props.options
      : []) as { label: string; value: string }[];
    const select = (value: string) => {
      props.setValue?.(value);
      void props.onChange?.();
    };
    return (
      <RadioGroup
        value={props.value}
        onValueChange={(value) => select(value as string)}
      >
        {options.map((option) => (
          <span key={option.value} className="inline-flex items-center gap-2">
            <RadioGroupItem value={option.value} />
            <Text size="sm" onClick={() => select(option.value)}>
              {option.label}
            </Text>
          </span>
        ))}
      </RadioGroup>
    );
  },
);
