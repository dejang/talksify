import * as React from "react"
import { cn } from "cn"
import * as RechartsPrimitive from "recharts"
import type { TooltipValueType } from "recharts"
import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  Line,
  LineChart,
  Pie,
  PieChart,
  XAxis,
  YAxis,
} from "recharts"
import { z } from "zod"
import {
  DynamicBooleanSchema,
  DynamicNumberSchema,
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
const THEMES = { light: "", dark: ".dark" } as const

const INITIAL_DIMENSION = { width: 320, height: 200 } as const
type TooltipNameType = number | string

export type ChartConfig = Record<
  string,
  {
    label?: React.ReactNode
    icon?: React.ComponentType
  } & (
    | { color?: string; theme?: never }
    | { color?: never; theme: Record<keyof typeof THEMES, string> }
  )
>

type ChartContextProps = {
  config: ChartConfig
}

const ChartContext = React.createContext<ChartContextProps | null>(null)

function useChart() {
  const context = React.useContext(ChartContext)

  if (!context) {
    throw new Error("useChart must be used within a <ChartContainer />")
  }

  return context
}

function ChartContainer({
  id,
  className,
  children,
  config,
  initialDimension = INITIAL_DIMENSION,
  ...props
}: React.ComponentProps<"div"> & {
  config: ChartConfig
  children: React.ComponentProps<
    typeof RechartsPrimitive.ResponsiveContainer
  >["children"]
  initialDimension?: {
    width: number
    height: number
  }
}) {
  const uniqueId = React.useId()
  const chartId = `chart-${id ?? uniqueId.replace(/:/g, "")}`

  return (
    <ChartContext.Provider value={{ config }}>
      <div
        data-slot="chart"
        data-chart={chartId}
        className={cn(
          "flex aspect-video justify-center text-sm [&_.recharts-text]:fill-muted-foreground [&_.recharts-cartesian-grid_line[stroke='#ccc']]:stroke-border [&_.recharts-curve.recharts-tooltip-cursor]:stroke-border [&_.recharts-dot[stroke='#fff']]:stroke-transparent [&_.recharts-layer]:outline-hidden [&_.recharts-polar-grid_[stroke='#ccc']]:stroke-border [&_.recharts-radial-bar-background-sector]:fill-muted [&_.recharts-rectangle.recharts-tooltip-cursor]:fill-muted [&_.recharts-reference-line_[stroke='#ccc']]:stroke-border [&_.recharts-sector]:outline-hidden [&_.recharts-sector[stroke='#fff']]:stroke-transparent [&_.recharts-surface]:outline-hidden",
          className
        )}
        {...props}
      >
        <ChartStyle id={chartId} config={config} />
        <RechartsPrimitive.ResponsiveContainer
          initialDimension={initialDimension}
        >
          {children}
        </RechartsPrimitive.ResponsiveContainer>
      </div>
    </ChartContext.Provider>
  )
}

const ChartStyle = ({ id, config }: { id: string; config: ChartConfig }) => {
  const colorConfig = Object.entries(config).filter(
    ([, config]) => config.theme ?? config.color
  )

  if (!colorConfig.length) {
    return null
  }

  return (
    <style
      dangerouslySetInnerHTML={{
        __html: Object.entries(THEMES)
          .map(
            ([theme, prefix]) => `
${prefix} [data-chart=${id}] {
${colorConfig
  .map(([key, itemConfig]) => {
    const color =
      itemConfig.theme?.[theme as keyof typeof itemConfig.theme] ??
      itemConfig.color
    return color ? `  --color-${key}: ${color};` : null
  })
  .join("\n")}
}
`
          )
          .join("\n"),
      }}
    />
  )
}

const ChartTooltip = RechartsPrimitive.Tooltip

function ChartTooltipContent({
  active,
  payload,
  className,
  indicator = "dot",
  hideLabel = false,
  hideIndicator = false,
  label,
  labelFormatter,
  labelClassName,
  formatter,
  color,
  nameKey,
  labelKey,
}: React.ComponentProps<typeof RechartsPrimitive.Tooltip> &
  React.ComponentProps<"div"> & {
    hideLabel?: boolean
    hideIndicator?: boolean
    indicator?: "line" | "dot" | "dashed"
    nameKey?: string
    labelKey?: string
  } & Omit<
    RechartsPrimitive.DefaultTooltipContentProps<
      TooltipValueType,
      TooltipNameType
    >,
    "accessibilityLayer"
  >) {
  const { config } = useChart()

  const tooltipLabel = React.useMemo(() => {
    if (hideLabel || !payload?.length) {
      return null
    }

    const [item] = payload
    const key = `${labelKey ?? item?.dataKey ?? item?.name ?? "value"}`
    const itemConfig = getPayloadConfigFromPayload(config, item, key)
    const value =
      !labelKey && typeof label === "string"
        ? (config[label]?.label ?? label)
        : itemConfig?.label

    if (labelFormatter) {
      return (
        <div className={cn("font-medium", labelClassName)}>
          {labelFormatter(value, payload)}
        </div>
      )
    }

    if (!value) {
      return null
    }

    return <div className={cn("font-medium", labelClassName)}>{value}</div>
  }, [
    label,
    labelFormatter,
    payload,
    hideLabel,
    labelClassName,
    config,
    labelKey,
  ])

  if (!active || !payload?.length) {
    return null
  }

  const nestLabel = payload.length === 1 && indicator !== "dot"

  return (
    <div
      data-slot="chart-tooltip"
      className={cn(
        "grid min-w-32 items-start gap-1.5 rounded-xl bg-popover px-3 py-2 text-sm text-popover-foreground shadow-xl",
        className
      )}
    >
      {!nestLabel ? tooltipLabel : null}
      <div className="grid gap-1.5">
        {payload
          .filter((item) => item.type !== "none")
          .map((item, index) => {
            const key = `${nameKey ?? item.name ?? item.dataKey ?? "value"}`
            const itemConfig = getPayloadConfigFromPayload(config, item, key)
            const indicatorColor = color ?? item.payload?.fill ?? item.color

            return (
              <div
                key={index}
                className={cn(
                  "flex w-full flex-wrap items-stretch gap-2 [&>svg]:h-2.5 [&>svg]:w-2.5 [&>svg]:text-muted-foreground",
                  indicator === "dot" && "items-center"
                )}
              >
                {formatter && item?.value !== undefined && item.name ? (
                  formatter(item.value, item.name, item, index, item.payload)
                ) : (
                  <>
                    {itemConfig?.icon ? (
                      <itemConfig.icon />
                    ) : (
                      !hideIndicator && (
                        <div
                          className={cn(
                            "shrink-0 rounded-[2px] border-(--color-border) bg-(--color-bg)",
                            {
                              "h-2.5 w-2.5": indicator === "dot",
                              "w-1": indicator === "line",
                              "w-0 border-[1.5px] border-dashed bg-transparent":
                                indicator === "dashed",
                              "my-0.5": nestLabel && indicator === "dashed",
                            }
                          )}
                          style={
                            {
                              "--color-bg": indicatorColor,
                              "--color-border": indicatorColor,
                            } as React.CSSProperties
                          }
                        />
                      )
                    )}
                    <div
                      className={cn(
                        "flex flex-1 justify-between gap-4 leading-none",
                        nestLabel ? "items-end" : "items-center"
                      )}
                    >
                      <div className="grid gap-1.5">
                        {nestLabel ? tooltipLabel : null}
                        <span className="text-muted-foreground">
                          {itemConfig?.label ?? item.name}
                        </span>
                      </div>
                      {item.value != null && (
                        <span className="font-medium text-foreground tabular-nums">
                          {typeof item.value === "number"
                            ? item.value.toLocaleString()
                            : String(item.value)}
                        </span>
                      )}
                    </div>
                  </>
                )}
              </div>
            )
          })}
      </div>
    </div>
  )
}

const ChartLegend = RechartsPrimitive.Legend

function ChartLegendContent({
  className,
  hideIcon = false,
  payload,
  verticalAlign = "bottom",
  nameKey,
}: React.ComponentProps<"div"> & {
  hideIcon?: boolean
  nameKey?: string
} & RechartsPrimitive.DefaultLegendContentProps) {
  const { config } = useChart()

  if (!payload?.length) {
    return null
  }

  return (
    <div
      className={cn(
        "flex items-center justify-center gap-4",
        verticalAlign === "top" ? "pb-3" : "pt-3",
        className
      )}
    >
      {payload
        .filter((item) => item.type !== "none")
        .map((item, index) => {
          const key = `${nameKey ?? item.dataKey ?? "value"}`
          const itemConfig = getPayloadConfigFromPayload(config, item, key)

          return (
            <div
              key={index}
              className={cn(
                "flex items-center gap-1.5 [&>svg]:h-3 [&>svg]:w-3 [&>svg]:text-muted-foreground"
              )}
            >
              {itemConfig?.icon && !hideIcon ? (
                <itemConfig.icon />
              ) : (
                <div
                  className="h-2 w-2 shrink-0 rounded-[2px]"
                  style={{
                    backgroundColor: item.color,
                  }}
                />
              )}
              {itemConfig?.label}
            </div>
          )
        })}
    </div>
  )
}

function getPayloadConfigFromPayload(
  config: ChartConfig,
  payload: unknown,
  key: string
) {
  if (typeof payload !== "object" || payload === null) {
    return undefined
  }

  const payloadPayload =
    "payload" in payload &&
    typeof payload.payload === "object" &&
    payload.payload !== null
      ? payload.payload
      : undefined

  let configLabelKey: string = key

  if (
    key in payload &&
    typeof payload[key as keyof typeof payload] === "string"
  ) {
    configLabelKey = payload[key as keyof typeof payload] as string
  } else if (
    payloadPayload &&
    key in payloadPayload &&
    typeof payloadPayload[key as keyof typeof payloadPayload] === "string"
  ) {
    configLabelKey = payloadPayload[
      key as keyof typeof payloadPayload
    ] as string
  }

  return configLabelKey in config ? config[configLabelKey] : config[key]
}

export {
  ChartContainer,
  ChartTooltip,
  ChartTooltipContent,
  ChartLegend,
  ChartLegendContent,
  ChartStyle,
}

const chartApi = {
  name: "Chart",
  schema: spec(
    z
      .object({
        type: z
          .enum(["bar", "line", "area", "pie"])
          .describe("Chart visualization type."),
        series: z
          .array(
            z
              .object({
                key: z.string().describe("Stable key for the series."),
                label: DynamicStringSchema.describe(
                  "REF:#/$defs/DynamicString|Display label for the series.",
                ),
                color: z
                  .enum(["chart-1", "chart-2", "chart-3", "chart-4", "chart-5"])
                  .describe("Theme chart color token.")
                  .optional(),
              })
              .strict(),
          )
          .describe(
            "Series definitions in order; series[i] corresponds to points[*].values[i].",
          ),
        points: z
          .array(
            z
              .object({
                label: DynamicStringSchema.describe(
                  "REF:#/$defs/DynamicString|Category or x-axis label.",
                ),
                values: z
                  .array(
                    DynamicNumberSchema.describe(
                      "REF:#/$defs/DynamicNumber|Numeric value for the matching series.",
                    ),
                  )
                  .describe("Numeric values matching the series array order."),
              })
              .strict(),
          )
          .describe("Data points plotted by the chart."),
        showLegend: DynamicBooleanSchema.describe(
          "REF:#/$defs/DynamicBoolean|Whether to display the chart legend.",
        ).optional(),
        showGrid: DynamicBooleanSchema.describe(
          "REF:#/$defs/DynamicBoolean|Whether to display cartesian grid lines.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyChart = createComponentImplementation(
  chartApi,
  ({ props }) => {
    const { type, showLegend, showGrid } = props;
    const series = props.series ?? [];
    const points = props.points ?? [];

    const config = React.useMemo<ChartConfig>(() => {
      const next: ChartConfig = {};
      if (type === "pie") {
        points.forEach((point, index) => {
          next[point.label] = {
            label: point.label,
            color: `var(--chart-${(index % 5) + 1})`,
          };
        });
        return next;
      }
      series.forEach((s, index) => {
        next[s.key] = {
          label: s.label,
          color: `var(--${s.color ?? `chart-${(index % 5) + 1}`})`,
        };
      });
      return next;
    }, [type, series, points]);

    const pieData = React.useMemo(
      () =>
        points.map((point) => ({
          label: point.label,
          value: point.values[0] ?? 0,
        })),
      [points],
    );

    const chartData = React.useMemo(
      () =>
        points.map((point) => {
          const row: Record<string, string | number> = { label: point.label };
          series.forEach((s, index) => {
            row[s.key] = point.values[index] ?? 0;
          });
          return row;
        }),
      [points, series],
    );

    if (type === "pie") {
      return (
        <ChartContainer config={config} className="aspect-auto h-60 w-full">
          <PieChart>
            <ChartTooltip content={<ChartTooltipContent nameKey="label" />} />
            {showLegend ? (
              <ChartLegend content={<ChartLegendContent nameKey="label" />} />
            ) : null}
            <Pie data={pieData} dataKey="value" nameKey="label">
              {pieData.map((_, index) => (
                <Cell
                  key={index}
                  fill={`var(--chart-${(index % 5) + 1})`}
                  className="stroke-background"
                />
              ))}
            </Pie>
          </PieChart>
        </ChartContainer>
      );
    }

    if (type === "bar") {
      return (
        <ChartContainer config={config} className="aspect-auto h-60 w-full">
          <BarChart data={chartData} margin={{ top: 12 }}>
            {showGrid ? <CartesianGrid vertical={false} /> : null}
            <XAxis dataKey="label" tickLine={false} axisLine={false} tickMargin={8} />
            <YAxis width="auto" tickLine={false} axisLine={false} />
            <ChartTooltip content={<ChartTooltipContent />} />
            {showLegend ? (
              <ChartLegend content={<ChartLegendContent />} />
            ) : null}
            {series.map((s) => (
              <Bar
                key={s.key}
                dataKey={s.key}
                fill={`var(--color-${s.key})`}
              />
            ))}
          </BarChart>
        </ChartContainer>
      );
    }

    if (type === "line") {
      return (
        <ChartContainer config={config} className="aspect-auto h-60 w-full">
          <LineChart data={chartData} margin={{ top: 12 }}>
            {showGrid ? <CartesianGrid vertical={false} /> : null}
            <XAxis dataKey="label" tickLine={false} axisLine={false} tickMargin={8} />
            <YAxis width="auto" tickLine={false} axisLine={false} />
            <ChartTooltip content={<ChartTooltipContent />} />
            {showLegend ? (
              <ChartLegend content={<ChartLegendContent />} />
            ) : null}
            {series.map((s) => (
              <Line
                key={s.key}
                type="monotone"
                dataKey={s.key}
                stroke={`var(--color-${s.key})`}
                strokeWidth={2}
                dot={false}
              />
            ))}
          </LineChart>
        </ChartContainer>
      );
    }

    if (series.length === 1 && chartData.length > 1) {
      const [{ key }] = series;
      return (
        <div
          data-wave
          className="relative -mx-(--gutter) bg-background before:absolute before:inset-x-0 before:bottom-full before:-z-10 before:h-screen before:bg-background"
        >
          <div className="flex justify-between px-(--gutter) text-[15px] text-muted-foreground">
            {[chartData[0], chartData[chartData.length - 1]].map((row, index) => (
              <span key={index}>
                {row.label}{" "}
                <span className="text-foreground tabular-nums">
                  {row[key].toLocaleString()}
                </span>
              </span>
            ))}
          </div>
          <ChartContainer config={config} className="aspect-auto h-48 w-full">
            <AreaChart
              data={chartData}
              margin={{ top: 8, right: 0, bottom: 0, left: 0 }}
            >
              <XAxis dataKey="label" hide />
              <YAxis hide domain={[0, "dataMax"]} />
              <ChartTooltip content={<ChartTooltipContent />} />
              <Area
                type="monotone"
                dataKey={key}
                stroke={`var(--color-${key})`}
                strokeWidth={2}
                fill="var(--card)"
                fillOpacity={1}
              />
            </AreaChart>
          </ChartContainer>
        </div>
      );
    }

    return (
      <ChartContainer config={config} className="aspect-auto h-60 w-full">
        <AreaChart data={chartData} margin={{ top: 12 }}>
          {showGrid ? <CartesianGrid vertical={false} /> : null}
          <XAxis dataKey="label" tickLine={false} axisLine={false} tickMargin={8} />
          <YAxis width="auto" tickLine={false} axisLine={false} />
          <ChartTooltip content={<ChartTooltipContent />} />
          {showLegend ? (
            <ChartLegend content={<ChartLegendContent />} />
          ) : null}
          {series.map((s) => (
            <Area
              key={s.key}
              type="monotone"
              dataKey={s.key}
              stroke={`var(--color-${s.key})`}
              fill={`var(--color-${s.key})`}
              fillOpacity={0.2}
            />
          ))}
        </AreaChart>
      </ChartContainer>
    );
  },
);
