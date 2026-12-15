import { Checkbox as CheckboxPrimitive } from "@base-ui/react/checkbox"
import { cn } from "cn"
import { CheckIcon } from "lucide-react"
import { z } from "zod"
import {
  DynamicBooleanSchema,
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { Text } from "./text"

function Checkbox({ className, ...props }: CheckboxPrimitive.Root.Props) {
  return (
    <CheckboxPrimitive.Root
      data-slot="checkbox"
      className={cn(
        "peer relative flex size-4.5 shrink-0 items-center justify-center rounded-sm border-[1.5px] border-input transition-colors outline-none group-has-disabled/field:opacity-50 group-has-[:focus-visible]/field-label:ring-0 group-has-[:focus-visible]/field-label:not-data-checked:border-input after:absolute after:-inset-x-3 after:-inset-y-2 focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 aria-invalid:aria-checked:border-primary data-checked:border-primary data-checked:bg-primary data-checked:text-primary-foreground group-has-[:focus-visible]/field-label:data-checked:border-primary",
        className
      )}
      {...props}
    >
      <CheckboxPrimitive.Indicator
        data-slot="checkbox-indicator"
        className="grid place-content-center text-current transition-none [&>svg]:size-3.5"
      >
        <CheckIcon
        />
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  )
}

export { Checkbox }

const checkboxApi = {
  name: "Checkbox",
  schema: spec(
    z
      .object({
        value: DynamicBooleanSchema.describe(
          "REF:#/$defs/DynamicBoolean|Whether the checkbox is checked. Bind it to a renderer-owned path under /ui/; the agent must not write to this path.",
        ).optional(),
        label: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Text shown next to the checkbox; clicking it toggles the checkbox.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyCheckbox = createComponentImplementation(
  checkboxApi,
  ({ props }) => {
    const toggle = () => props.setValue?.(!props.value);
    return (
      <span className="inline-flex items-center gap-2 align-middle">
        <Checkbox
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
