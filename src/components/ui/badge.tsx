import { mergeProps } from "@base-ui/react/merge-props"
import { useRender } from "@base-ui/react/use-render"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"
import { z } from "zod"
import { ChildListSchema, spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { renderChildren } from "@/a2ui/render-children"

const badgeVariants = cva(
  "group/badge inline-flex h-5.25 w-fit align-middle shrink-0 items-center justify-center gap-1 overflow-hidden rounded-sm border border-transparent px-1.75 text-[13px] leading-none font-semibold whitespace-nowrap transition-colors focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 has-data-[icon=inline-end]:pr-1.5 has-data-[icon=inline-start]:pl-1.5 aria-invalid:border-destructive aria-invalid:ring-destructive/20 **:data-[slot=text]:text-[13px] **:data-[slot=text]:leading-none [&>svg]:pointer-events-none [&>svg]:size-3!",
  {
    variants: {
      variant: {
        default: "bg-primary text-primary-foreground [a]:hover:bg-primary/80",
        secondary:
          "bg-secondary text-secondary-foreground [a]:hover:bg-secondary/80",
        destructive:
          "px-0 text-destructive focus-visible:ring-destructive/20",
        outline:
          "border-input [a]:hover:bg-muted [a]:hover:text-muted-foreground",
        ghost:
          "hover:bg-muted hover:text-muted-foreground dark:hover:bg-muted/50",
        link: "text-primary underline-offset-4 hover:underline",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  }
)

function Badge({
  className,
  variant = "default",
  render,
  ...props
}: useRender.ComponentProps<"span"> & VariantProps<typeof badgeVariants>) {
  return useRender({
    defaultTagName: "span",
    props: mergeProps<"span">(
      {
        className: cn(badgeVariants({ variant }), className),
      },
      props
    ),
    render,
    state: {
      slot: "badge",
      variant,
    },
  })
}

export { Badge, badgeVariants }

const badgeApi = {
  name: "Badge",
  schema: spec(
    z
      .object({
        variant: z
          .enum(["default", "secondary", "destructive", "outline", "ghost", "link"])
          .default("default")
          .describe("Visual badge style.")
          .optional(),
        children: ChildListSchema.describe(
          "REF:#/$defs/ChildList|The content of the badge, typically a Text component.",
        ),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyBadge = createComponentImplementation(
  badgeApi,
  ({ props, buildChild }) => {
    return (
      <Badge variant={props.variant}>
        {renderChildren(props.children, buildChild)}
      </Badge>
    );
  },
);
