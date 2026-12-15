import { z } from "zod";
import {
  ActionSchema,
  DynamicBooleanSchema,
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0";
import { createComponentImplementation } from "@a2ui/react"
import { Button as ButtonPrimitive } from "@base-ui/react/button"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"
import { useCallback } from "react"

const buttonVariants = cva(
  "group/button inline-flex shrink-0 items-center justify-center rounded-lg border border-transparent bg-clip-padding text-base font-semibold whitespace-nowrap transition-colors outline-none select-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 active:not-aria-[haspopup]:translate-y-px disabled:pointer-events-none disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  {
    variants: {
      variant: {
        default: "bg-primary text-primary-foreground hover:bg-primary/80",
        outline:
          "border-input hover:border-foreground aria-expanded:border-foreground",
        secondary:
          "bg-secondary text-secondary-foreground hover:bg-[color-mix(in_oklch,var(--secondary),var(--foreground)_5%)] aria-expanded:bg-secondary aria-expanded:text-secondary-foreground",
        ghost:
          "underline decoration-transparent underline-offset-4 hover:decoration-current aria-expanded:decoration-current",
        destructive:
          "border-destructive/55 text-destructive hover:bg-destructive hover:text-background focus-visible:ring-destructive/20",
        link: "text-primary underline-offset-4 hover:underline",
      },
      size: {
        default:
          "h-9.5 gap-2 px-4.5 has-data-[icon=inline-end]:pr-4 has-data-[icon=inline-start]:pl-4",
        xs: "h-6 gap-1 px-2 text-xs has-data-[icon=inline-end]:pr-1.5 has-data-[icon=inline-start]:pl-1.5 [&_svg:not([class*='size-'])]:size-3",
        sm: "h-8 gap-1.5 px-3 text-[0.9rem] has-data-[icon=inline-end]:pr-2.5 has-data-[icon=inline-start]:pl-2.5 [&_svg:not([class*='size-'])]:size-3.5",
        lg: "h-11 gap-2 px-5 has-data-[icon=inline-end]:pr-4.5 has-data-[icon=inline-start]:pl-4.5",
        icon: "size-8",
        "icon-xs":
          "size-6 [&_svg:not([class*='size-'])]:size-3",
        "icon-sm": "size-7",
        "icon-lg": "size-9",
      },
    },
    compoundVariants: [
      { variant: "ghost", size: "default", className: "px-3" },
      {
        variant: "ghost",
        size: ["icon", "icon-xs", "icon-sm", "icon-lg"],
        className: "hover:bg-muted",
      },
    ],
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

function Button({
  className,
  variant = "default",
  size = "default",
  ...props
}: ButtonPrimitive.Props & VariantProps<typeof buttonVariants>) {
  return (
    <ButtonPrimitive
      data-slot="button"
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  )
}

export { Button, buttonVariants }

const buttonApi = {
  name: "Button",
  schema: spec(
    z
      .object({
        label: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|The text displayed inside the button.",
        ),
        action: ActionSchema.describe(
          "REF:#/$defs/Action|The action dispatched when the user clicks the button.",
        ),
        variant: z
          .enum([
            "default",
            "outline",
            "secondary",
            "ghost",
            "destructive",
            "link",
          ])
          .default("default")
          .describe("Visual button style.")
          .optional(),
        size: z
          .enum([
            "default",
            "xs",
            "sm",
            "lg",
            "icon",
            "icon-xs",
            "icon-sm",
            "icon-lg",
          ])
          .default("default")
          .describe("Button size.")
          .optional(),
        disabled: DynamicBooleanSchema.describe(
          "REF:#/$defs/DynamicBoolean|Disables the button when true.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyButton = createComponentImplementation(
  buttonApi,
  ({ props, accessibilityRef }) => {
    const handleClick = useCallback(() => {
      void props.action?.();
    }, [props.action]);

    return (
      <Button
        ref={accessibilityRef}
        variant={props.variant}
        size={props.size}
        disabled={props.disabled}
        onClick={handleClick}
      >
        {props.label}
      </Button>
    );
  },
);
