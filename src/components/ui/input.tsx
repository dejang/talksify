import * as React from "react"
import { Input as InputPrimitive } from "@base-ui/react/input"
import { cn } from "cn"
import { z } from "zod"
import { DynamicStringSchema, spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"

function Input({ className, type, ...props }: React.ComponentProps<"input">) {
  return (
    <InputPrimitive
      type={type}
      data-slot="input"
      className={cn(
        "field-line h-9 w-full min-w-0 py-1 text-[17px] outline-none file:inline-flex file:h-6 file:border-0 file:bg-transparent file:text-sm file:font-medium file:text-foreground placeholder:text-muted-foreground disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50",
        className
      )}
      {...props}
    />
  )
}

export { Input }

const inputApi = {
  name: "Input",
  schema: spec(
    z
      .object({
        value: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|The current text value. Bind it to a renderer-owned path under /ui/; the agent must not write to this path.",
        ).optional(),
        placeholder: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Hint text shown while the field is empty.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyInput = createComponentImplementation(
  inputApi,
  ({ props }) => {
    return (
      <Input
        value={props.value}
        placeholder={props.placeholder}
        onChange={(event) => props.setValue?.(event.currentTarget.value)}
      />
    );
  },
);
