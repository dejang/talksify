import * as React from "react"
import { cn } from "cn"
import { z } from "zod"
import { DynamicStringSchema, spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"

function Textarea({ className, ...props }: React.ComponentProps<"textarea">) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        "field-line flex field-sizing-content min-h-16 w-full py-2 text-[17px] outline-none placeholder:text-muted-foreground disabled:cursor-not-allowed disabled:opacity-50",
        className
      )}
      {...props}
    />
  )
}

export { Textarea }

const textareaApi = {
  name: "Textarea",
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

export const TalksifyTextarea = createComponentImplementation(
  textareaApi,
  ({ props }) => {
    return (
      <Textarea
        value={props.value}
        placeholder={props.placeholder}
        onChange={(event) => props.setValue?.(event.currentTarget.value)}
      />
    );
  },
);
