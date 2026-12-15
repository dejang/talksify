import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"
import { z } from "zod"
import {
  ChildListSchema,
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { renderChildren } from "@/a2ui/render-children"
import { Text } from "./text"

function Empty({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="empty"
      className={cn(
        "flex w-full min-w-0 flex-1 flex-col items-center justify-center gap-4 rounded-xl border-dashed p-6 text-center text-balance",
        className
      )}
      {...props}
    />
  )
}

function EmptyHeader({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="empty-header"
      className={cn("flex max-w-sm flex-col items-center gap-2", className)}
      {...props}
    />
  )
}

const emptyMediaVariants = cva(
  "mb-2 flex shrink-0 items-center justify-center [&_svg]:pointer-events-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        default: "bg-transparent",
        icon: "flex size-8 shrink-0 items-center justify-center rounded-lg bg-muted text-foreground [&_svg:not([class*='size-'])]:size-4",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  }
)

function EmptyMedia({
  className,
  variant = "default",
  ...props
}: React.ComponentProps<"div"> & VariantProps<typeof emptyMediaVariants>) {
  return (
    <div
      data-slot="empty-icon"
      data-variant={variant}
      className={cn(emptyMediaVariants({ variant, className }))}
      {...props}
    />
  )
}

function EmptyTitle({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="empty-title"
      className={cn(
        "font-heading text-sm font-medium tracking-tight",
        className
      )}
      {...props}
    />
  )
}

function EmptyDescription({ className, ...props }: React.ComponentProps<"p">) {
  return (
    <div
      data-slot="empty-description"
      className={cn(
        "text-sm/relaxed text-muted-foreground [&>a]:underline [&>a]:underline-offset-4 [&>a:hover]:text-primary",
        className
      )}
      {...props}
    />
  )
}

function EmptyContent({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="empty-content"
      className={cn(
        "flex w-full max-w-sm min-w-0 flex-col items-center gap-2.5 text-sm text-balance",
        className
      )}
      {...props}
    />
  )
}

export {
  Empty,
  EmptyHeader,
  EmptyTitle,
  EmptyDescription,
  EmptyContent,
  EmptyMedia,
}

const emptyApi = {
  name: "Empty",
  schema: spec(
    z
      .object({
        title: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Heading describing the empty state.",
        ),
        description: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Supporting explanation or guidance.",
        ).optional(),
        media: ChildListSchema.describe(
          "REF:#/$defs/ChildList|Optional visual such as an Avatar or Badge.",
        ).optional(),
        actions: ChildListSchema.describe(
          "REF:#/$defs/ChildList|Optional call-to-action components such as a Button.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyEmpty = createComponentImplementation(
  emptyApi,
  ({ props, buildChild }) => {
    return (
      <Empty>
        <EmptyHeader>
          {props.media && props.media.length > 0 ? (
            <EmptyMedia>{renderChildren(props.media, buildChild)}</EmptyMedia>
          ) : null}
          <EmptyTitle>
            <Text size="sm">
              {props.title}
            </Text>
          </EmptyTitle>
          {props.description ? (
            <EmptyDescription>
              <Text size="sm" color="muted">
                {props.description}
              </Text>
            </EmptyDescription>
          ) : null}
        </EmptyHeader>
        {props.actions && props.actions.length > 0 ? (
          <EmptyContent>
            {renderChildren(props.actions, buildChild)}
          </EmptyContent>
        ) : null}
      </Empty>
    );
  },
);
