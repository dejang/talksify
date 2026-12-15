import * as React from "react"
import { cn } from "cn"
import { z } from "zod"
import { ChildListSchema, spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { renderChildren } from "@/a2ui/render-children"

function Card({
  className,
  size = "default",
  ...props
}: React.ComponentProps<"div"> & { size?: "default" | "sm" }) {
  return (
    <div
      data-slot="card"
      data-size={size}
      className={cn(
        "group/card flex flex-col gap-(--card-spacing) text-sm [--card-spacing:--spacing(4)] has-data-wave:relative has-data-wave:isolate has-data-wave:-mx-(--gutter) has-data-wave:overflow-clip has-data-wave:bg-card has-data-wave:px-(--gutter) has-data-wave:pb-8 [main>*>[data-slot=column]>:last-child>&]:has-data-wave:-mb-8 [main>*>[data-slot=column]>:last-child>&]:has-data-wave:grow data-[size=sm]:[--card-spacing:--spacing(3)]",
        className
      )}
      {...props}
    />
  )
}

function CardHeader({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="card-header"
      className={cn(
        "group/card-header @container/card-header grid auto-rows-min items-start gap-1 has-data-[slot=card-action]:grid-cols-[1fr_auto] has-data-[slot=card-description]:grid-rows-[auto_auto] [&>:first-child>[data-slot=text]]:[--text-scale:1.3] [.border-b]:pb-(--card-spacing)",
        className
      )}
      {...props}
    />
  )
}

function CardTitle({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="card-title"
      className={cn(
        "font-heading text-base leading-snug font-medium group-data-[size=sm]/card:text-sm",
        className
      )}
      {...props}
    />
  )
}

function CardDescription({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="card-description"
      className={cn("text-sm text-muted-foreground", className)}
      {...props}
    />
  )
}

function CardAction({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="card-action"
      className={cn(
        "col-start-2 row-span-2 row-start-1 self-start justify-self-end",
        className
      )}
      {...props}
    />
  )
}

function CardContent({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="card-content"
      className={cn("flex flex-col gap-4", className)}
      {...props}
    />
  )
}

function CardFooter({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="card-footer"
      className={cn(
        "flex flex-wrap items-center gap-2",
        className
      )}
      {...props}
    />
  )
}

export {
  Card,
  CardHeader,
  CardFooter,
  CardTitle,
  CardAction,
  CardDescription,
  CardContent,
}

const cardApi = {
  name: "Card",
  schema: spec(
    z
      .object({
        size: z
          .enum(["default", "sm"])
          .default("default")
          .describe("Card density. 'sm' uses tighter spacing.")
          .optional(),
        header: ChildListSchema.describe(
          "REF:#/$defs/ChildList|Optional header content rendered in the card header area, typically Text components.",
        ).optional(),
        children: ChildListSchema.describe(
          "REF:#/$defs/ChildList|The main card content, e.g. Chart, Table, Item, CodeBlock, Image, Text, or interactive controls.",
        ),
        footer: ChildListSchema.describe(
          "REF:#/$defs/ChildList|Optional footer content rendered in the card footer area, typically action components like Button.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyCard = createComponentImplementation(
  cardApi,
  ({ props, buildChild }) => {
    return (
      <Card size={props.size}>
        {props.header && props.header.length > 0 ? (
          <CardHeader>{renderChildren(props.header, buildChild)}</CardHeader>
        ) : null}
        <CardContent>{renderChildren(props.children, buildChild)}</CardContent>
        {props.footer && props.footer.length > 0 ? (
          <CardFooter>{renderChildren(props.footer, buildChild)}</CardFooter>
        ) : null}
      </Card>
    );
  },
);
