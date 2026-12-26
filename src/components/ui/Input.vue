<script setup lang="ts">
import type { HTMLAttributes } from "vue";
import { cn } from "@/lib/utils";

const props = defineProps<{
  modelValue?: string;
  placeholder?: string;
  disabled?: boolean;
  class?: HTMLAttributes["class"];
}>();

const emit = defineEmits<{
  "update:modelValue": [value: string];
  enter: [];
}>();
</script>

<template>
  <input
    :value="modelValue"
    :placeholder="placeholder"
    :disabled="disabled"
    :class="
      cn(
        'shadcn-input flex h-8 w-full rounded-md border border-input bg-background px-2.5 py-1 text-xs shadow-xs placeholder:text-muted-foreground disabled:cursor-not-allowed disabled:opacity-50',
        props.class,
      )
    "
    @input="
      emit('update:modelValue', ($event.target as HTMLInputElement).value)
    "
    @keydown.enter="emit('enter')"
  />
</template>
