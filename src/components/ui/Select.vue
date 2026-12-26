<script setup lang="ts">
import { Check, ChevronDown } from "lucide-vue-next";
import {
  SelectContent,
  SelectItem,
  SelectItemIndicator,
  SelectItemText,
  SelectPortal,
  SelectRoot,
  SelectTrigger,
  SelectValue,
  SelectViewport,
} from "reka-ui";

export interface SelectOption {
  label: string;
  value: string;
}

defineProps<{
  modelValue: string | null;
  options: SelectOption[];
  placeholder?: string;
}>();

const emit = defineEmits<{
  "update:modelValue": [value: string];
}>();
</script>

<template>
  <SelectRoot
    :model-value="modelValue ?? undefined"
    @update:model-value="(val) => emit('update:modelValue', String(val))"
  >
    <SelectTrigger
      class="shadcn-input inline-flex h-8 min-w-[230px] items-center justify-between gap-2 rounded-md border border-input bg-background px-2.5 text-xs shadow-xs hover:bg-accent/40 cursor-pointer"
    >
      <SelectValue :placeholder="placeholder || '选择设备'" class="truncate" />
      <ChevronDown class="size-3.5 shrink-0 opacity-60 transition-transform duration-150" />
    </SelectTrigger>

    <SelectPortal>
      <SelectContent
        position="popper"
        :side-offset="4"
        class="animate-popover z-50 min-w-[var(--reka-select-trigger-width)] origin-top overflow-hidden rounded-md border border-border bg-popover text-popover-foreground shadow-md"
      >
        <SelectViewport class="p-1">
          <SelectItem
            v-for="opt in options"
            :key="opt.value"
            :value="opt.value"
            class="relative flex w-full cursor-pointer select-none items-center rounded-sm py-1.5 pl-7 pr-2.5 text-xs outline-none transition-colors duration-100 data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground"
          >
            <span
              class="absolute left-2 flex size-3.5 items-center justify-center"
            >
              <SelectItemIndicator>
                <Check class="size-3.5" />
              </SelectItemIndicator>
            </span>
            <SelectItemText>{{ opt.label }}</SelectItemText>
          </SelectItem>
        </SelectViewport>
      </SelectContent>
    </SelectPortal>
  </SelectRoot>
</template>
