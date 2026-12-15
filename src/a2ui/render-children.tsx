import { Fragment, type ReactNode } from "react"

type ChildRef = string | { id: string; basePath: string }

export function renderChildren(
  children: readonly ChildRef[] | undefined,
  buildChild: (id: string, basePath?: string) => ReactNode,
): ReactNode[] {
  return (children ?? []).map((child) =>
    typeof child === "string" ? (
      <Fragment key={child}>{buildChild(child)}</Fragment>
    ) : (
      <Fragment key={`${child.id}:${child.basePath}`}>
        {buildChild(child.id, child.basePath)}
      </Fragment>
    ),
  )
}