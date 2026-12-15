import * as React from "react"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"
import { z } from "zod"
import { ChildListSchema, spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { renderChildren } from "@/a2ui/render-children"

const alertVariants = cva(
  "group/alert relative grid w-full gap-0.5 text-left text-sm has-data-[slot=alert-action]:relative has-data-[slot=alert-action]:pr-18 has-[>svg]:grid-cols-[auto_1fr] has-[>svg]:gap-x-2 *:[svg]:row-span-2 *:[svg]:translate-y-0.5 *:[svg]:text-current *:[svg:not([class*='size-'])]:size-4",
  {
    variants: {
      variant: {
        default: "",
        destructive:
          "text-destructive *:data-[slot=alert-description]:text-destructive/90 *:[svg]:text-current",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  }
)

function Alert({
  className,
  variant,
  ...props
}: React.ComponentProps<"div"> & VariantProps<typeof alertVariants>) {
  return (
    <div
      data-slot="alert"
      role="alert"
      className={cn(alertVariants({ variant }), className)}
      {...props}
    />
  )
}

function AlertTitle({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="alert-title"
      className={cn(
        "font-medium group-has-[>svg]/alert:col-start-2 [&_a]:underline [&_a]:underline-offset-3 [&_a]:hover:text-foreground",
        className
      )}
      {...props}
    />
  )
}

function AlertDescription({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="alert-description"
      className={cn(
        "text-sm text-balance text-muted-foreground md:text-pretty [&_a]:underline [&_a]:underline-offset-3 [&_a]:hover:text-foreground [&_p:not(:last-child)]:mb-4",
        className
      )}
      {...props}
    />
  )
}

function AlertAction({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="alert-action"
      className={cn("absolute top-2 right-2", className)}
      {...props}
    />
  )
}

export { Alert, AlertTitle, AlertDescription, AlertAction }

const alertApi = {
  name: "Alert",
  schema: spec(
    z
      .object({
        variant: z
          .enum(["default", "destructive"])
          .default("default")
          .describe("Visual alert style. 'destructive' renders errors and warnings.")
          .optional(),
        children: ChildListSchema.describe(
          "REF:#/$defs/ChildList|The alert content, typically Text components for the title and description plus optional action components.",
        ),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyAlert = createComponentImplementation(
  alertApi,
  ({ props, buildChild }) => {
    return (
      <Alert variant={props.variant}>
        {renderChildren(props.children, buildChild)}
      </Alert>
    );
  },
);
