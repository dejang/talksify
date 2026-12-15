import * as React from "react"
import { format } from "date-fns"
import { CalendarIcon } from "lucide-react"
import { z } from "zod"
import {
  ActionSchema,
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { Button } from "./button"
import { Calendar, formatISODate, parseISODate } from "./calendar"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "./popover"
import { Text } from "./text"

type DatePickerProps = {
  value?: string
  placeholder?: string
  onSelect?: (date: Date | undefined) => void
}

export function DatePicker({
  value,
  placeholder,
  onSelect,
}: DatePickerProps) {
  const [open, setOpen] = React.useState(false)
  const selectedDate = React.useMemo(() => parseISODate(value), [value])

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        render={
          <Button
            variant="outline"
            data-empty={!selectedDate}
            className="field-line h-9 w-full justify-start rounded-none border-0 px-0 text-left font-normal transition-[background-size] data-[empty=true]:text-muted-foreground"
          />
        }
      >
        <CalendarIcon />
        <Text color={selectedDate ? "default" : "muted"}>
          {selectedDate
            ? format(selectedDate, "PPP")
            : placeholder ?? "Pick a date"}
        </Text>
      </PopoverTrigger>
      <PopoverContent className="w-auto p-0">
        <Calendar
          mode="single"
          selected={selectedDate}
          onSelect={(date) => {
            onSelect?.(date)
            setOpen(false)
          }}
        />
      </PopoverContent>
    </Popover>
  )
}

const datePickerApi = {
  name: "DatePicker",
  schema: spec(
    z
      .object({
        value: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Selected date as an ISO YYYY-MM-DD string. Bind it to a renderer-owned path under /ui/; the agent must not write to this path.",
        ).optional(),
        placeholder: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Hint text shown when no date is selected. Defaults to 'Pick a date'.",
        ).optional(),
        onChange: ActionSchema.describe(
          "REF:#/$defs/Action|Dispatched when the user selects a date.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
}

export const TalksifyDatePicker = createComponentImplementation(
  datePickerApi,
  ({ props }) => {
    const [localValue, setLocalValue] = React.useState("")
    const currentValue = props.value ?? localValue
    return (
      <DatePicker
        value={currentValue}
        placeholder={props.placeholder}
        onSelect={(date) => {
          const next = date ? formatISODate(date) : ""
          setLocalValue(next)
          props.setValue?.(next)
          void props.onChange?.()
        }}
      />
    )
  },
)
