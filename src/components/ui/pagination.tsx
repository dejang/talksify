import * as React from "react"
import { cn } from "cn"

import { Button } from "@/components/ui/button"
import { ChevronLeftIcon, ChevronRightIcon, MoreHorizontalIcon } from "lucide-react"
import { z } from "zod"
import {
  ActionSchema,
  DynamicNumberSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"

function Pagination({ className, ...props }: React.ComponentProps<"nav">) {
  return (
    <nav
      aria-label="pagination"
      data-slot="pagination"
      className={cn("mx-auto flex w-full justify-center", className)}
      {...props}
    />
  )
}

function PaginationContent({
  className,
  ...props
}: React.ComponentProps<"ul">) {
  return (
    <ul
      data-slot="pagination-content"
      className={cn("flex items-center gap-0.5", className)}
      {...props}
    />
  )
}

function PaginationItem({ ...props }: React.ComponentProps<"li">) {
  return <li data-slot="pagination-item" {...props} />
}

type PaginationLinkProps = {
  isActive?: boolean
} & Pick<React.ComponentProps<typeof Button>, "size"> &
  React.ComponentProps<"a">

function PaginationLink({
  className,
  isActive,
  size = "icon",
  children,
  ...props
}: PaginationLinkProps) {
  return (
    <Button
      variant={isActive ? "outline" : "ghost"}
      size={size}
      className={cn(className)}
      nativeButton={false}
      render={
        <a
          aria-current={isActive ? "page" : undefined}
          data-slot="pagination-link"
          data-active={isActive}
          {...props}
        >
          {children}
        </a>
      }
    />
  )
}

function PaginationPrevious({
  className,
  text = "Previous",
  ...props
}: React.ComponentProps<typeof PaginationLink> & { text?: string }) {
  return (
    <PaginationLink
      aria-label="Go to previous page"
      size="default"
      className={cn("pl-1.5!", className)}
      {...props}
    >
      <ChevronLeftIcon data-icon="inline-start" />
      <span className="hidden sm:block">{text}</span>
    </PaginationLink>
  )
}

function PaginationNext({
  className,
  text = "Next",
  ...props
}: React.ComponentProps<typeof PaginationLink> & { text?: string }) {
  return (
    <PaginationLink
      aria-label="Go to next page"
      size="default"
      className={cn("pr-1.5!", className)}
      {...props}
    >
      <span className="hidden sm:block">{text}</span>
      <ChevronRightIcon data-icon="inline-end" />
    </PaginationLink>
  )
}

function PaginationEllipsis({
  className,
  ...props
}: React.ComponentProps<"span">) {
  return (
    <span
      aria-hidden
      data-slot="pagination-ellipsis"
      className={cn(
        "flex size-8 items-center justify-center [&_svg:not([class*='size-'])]:size-4",
        className
      )}
      {...props}
    >
      <MoreHorizontalIcon
      />
      <span className="sr-only">More pages</span>
    </span>
  )
}

export {
  Pagination,
  PaginationContent,
  PaginationEllipsis,
  PaginationItem,
  PaginationLink,
  PaginationNext,
  PaginationPrevious,
}

const paginationApi = {
  name: "Pagination",
  schema: spec(
    z
      .object({
        page: DynamicNumberSchema.describe(
          "REF:#/$defs/DynamicNumber|Current 1-based page number. Bind it to a renderer-owned path under /ui/; the agent must not write to this path.",
        ),
        totalPages: DynamicNumberSchema.describe(
          "REF:#/$defs/DynamicNumber|Total number of pages.",
        ),
        onChange: ActionSchema.describe(
          "REF:#/$defs/Action|Dispatched when the user navigates to a different page.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyPagination = createComponentImplementation(
  paginationApi,
  ({ props }) => {
    const rawTotal = Number.isFinite(props.totalPages) ? Math.floor(props.totalPages) : 1;
    const total = Math.max(1, rawTotal);
    const rawPage = Number.isFinite(props.page) ? Math.floor(props.page) : 1;
    const current = Math.min(Math.max(1, rawPage), total);

    const goTo = (event: React.MouseEvent, target: number) => {
      event.preventDefault();
      if (target !== current && target >= 1 && target <= total) {
        props.setPage?.(target);
        void props.onChange?.();
      }
    };

    const pages: (number | "ellipsis")[] = [];
    if (total <= 7) {
      for (let i = 1; i <= total; i++) {
        pages.push(i);
      }
    } else {
      pages.push(1);
      const start = Math.max(2, current - 1);
      const end = Math.min(total - 1, current + 1);
      if (start > 2) {
        pages.push("ellipsis");
      }
      for (let i = start; i <= end; i++) {
        pages.push(i);
      }
      if (end < total - 1) {
        pages.push("ellipsis");
      }
      pages.push(total);
    }

    return (
      <Pagination>
        <PaginationContent>
          <PaginationItem>
            <PaginationPrevious
              href="#"
              aria-disabled={current <= 1}
              onClick={(event) => goTo(event, current - 1)}
            />
          </PaginationItem>
          {pages.map((page, idx) =>
            page === "ellipsis" ? (
              <PaginationItem key={`ellipsis-${idx}`}>
                <PaginationEllipsis />
              </PaginationItem>
            ) : (
              <PaginationItem key={page}>
                <PaginationLink
                  href="#"
                  isActive={page === current}
                  aria-label={`Go to page ${page}`}
                  onClick={(event) => goTo(event, page)}
                >
                  {page}
                </PaginationLink>
              </PaginationItem>
            ),
          )}
          <PaginationItem>
            <PaginationNext
              href="#"
              aria-disabled={current >= total}
              onClick={(event) => goTo(event, current + 1)}
            />
          </PaginationItem>
        </PaginationContent>
      </Pagination>
    );
  },
);
