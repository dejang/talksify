import * as React from "react"
import { cn } from "cn"
import { z } from "zod"
import { ChildListSchema, DynamicStringSchema, spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { renderChildren } from "@/a2ui/render-children"
import { Text } from "./text"

function Table({ className, ...props }: React.ComponentProps<"table">) {
  return (
    <div
      data-slot="table-container"
      className="relative w-full overflow-x-auto"
    >
      <table
        data-slot="table"
        className={cn("w-full caption-bottom text-sm", className)}
        {...props}
      />
    </div>
  )
}

function TableHeader({ className, ...props }: React.ComponentProps<"thead">) {
  return (
    <thead
      data-slot="table-header"
      className={cn("[&_tr]:border-b", className)}
      {...props}
    />
  )
}

function TableBody({ className, ...props }: React.ComponentProps<"tbody">) {
  return (
    <tbody
      data-slot="table-body"
      className={cn("[&_tr:last-child]:border-0", className)}
      {...props}
    />
  )
}

function TableFooter({ className, ...props }: React.ComponentProps<"tfoot">) {
  return (
    <tfoot
      data-slot="table-footer"
      className={cn(
        "border-t bg-muted/50 font-medium [&>tr]:last:border-b-0",
        className
      )}
      {...props}
    />
  )
}

function TableRow({ className, ...props }: React.ComponentProps<"tr">) {
  return (
    <tr
      data-slot="table-row"
      className={cn(
        "border-b data-[state=selected]:bg-muted",
        className
      )}
      {...props}
    />
  )
}

function TableHead({ className, ...props }: React.ComponentProps<"th">) {
  return (
    <th
      data-slot="table-head"
      className={cn(
        "pr-7 pb-2 text-left align-middle font-medium whitespace-nowrap text-muted-foreground last:pr-0",
        className
      )}
      {...props}
    />
  )
}

function TableCell({ className, ...props }: React.ComponentProps<"td">) {
  return (
    <td
      data-slot="table-cell"
      className={cn(
        "py-2.75 pr-7 align-middle whitespace-nowrap last:pr-0",
        className
      )}
      {...props}
    />
  )
}

function TableCaption({
  className,
  ...props
}: React.ComponentProps<"caption">) {
  return (
    <caption
      data-slot="table-caption"
      className={cn("mt-4 text-sm text-muted-foreground", className)}
      {...props}
    />
  )
}

export {
  Table,
  TableHeader,
  TableBody,
  TableFooter,
  TableHead,
  TableRow,
  TableCell,
  TableCaption,
}

const tableColumnSchema = z
  .object({
    label: DynamicStringSchema.describe(
      "REF:#/$defs/DynamicString|Column header text.",
    ),
    align: z
      .enum(["left", "center", "right"])
      .describe("Text alignment for cells in this column.")
      .optional(),
    children: ChildListSchema.describe(
      "REF:#/$defs/ChildList|Small display components for this column, one per row in row order: Checkbox, Badge, Progress, Avatar or Text. Leave the matching cell text empty.",
    ).optional(),
  })
  .strict()

const tableApi = {
  name: "Table",
  schema: spec(
    z
      .object({
        caption: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Optional table caption.",
        ).optional(),
        columns: z
          .array(tableColumnSchema)
          .describe("Column definitions in order."),
        rows: z
          .array(
            z
              .object({
                cells: z
                  .array(
                    DynamicStringSchema.describe(
                      "REF:#/$defs/DynamicString|Cell text.",
                    ),
                  )
                  .describe("Cell values matching column order."),
              })
              .strict(),
          )
          .describe("Table data rows."),
      })
      .strict(),
    { mixins: [] },
  ),
};

const tableAlignClass: Record<"left" | "center" | "right", string> = {
  left: "text-left",
  center: "text-center",
  right: "text-right",
}

export const TalksifyTable = createComponentImplementation(
  tableApi,
  ({ props, buildChild }) => {
    const columns = props.columns ?? [];
    const rows = props.rows ?? [];
    return (
      <Table>
        {props.caption ? (
          <TableCaption>
            <Text size="sm" color="muted">
              {props.caption}
            </Text>
          </TableCaption>
        ) : null}
        <TableHeader>
          <TableRow>
            {columns.map((column, index) => (
              <TableHead
                key={index}
                className={tableAlignClass[column.align ?? "left"]}
              >
                <Text size="sm">
                  {column.label}
                </Text>
              </TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((row, rowIndex) => (
            <TableRow key={rowIndex}>
              {row.cells.map((cell, cellIndex) => {
                const column = columns[cellIndex];
                return (
                  <TableCell
                    key={cellIndex}
                    className={tableAlignClass[column?.align ?? "left"]}
                  >
                    {column?.children ? (
                      <div className="pointer-events-none">
                        {renderChildren(
                          column.children.slice(rowIndex, rowIndex + 1),
                          buildChild,
                        )}
                      </div>
                    ) : (
                      <Text size="sm">{cell}</Text>
                    )}
                  </TableCell>
                );
              })}
            </TableRow>
          ))}
        </TableBody>
      </Table>
    );
  },
);
