<script setup lang="ts">
import {
  AlertCircle,
  AlertTriangle,
  CheckCircle2,
  Info,
  X,
} from "lucide-vue-next";
import { toast } from "@/composables/useToast";
</script>

<template>
  <TransitionGroup
    tag="div"
    name="toast"
    class="pointer-events-none fixed bottom-4 right-4 z-50 flex max-w-sm flex-col gap-2"
  >
    <div
      v-for="item in toast.items.value"
      :key="item.id"
      class="pointer-events-auto flex items-start gap-2.5 rounded-lg border border-border bg-popover px-3.5 py-2.5 text-xs text-popover-foreground shadow-lg"
    >
      <CheckCircle2
        v-if="item.kind === 'success'"
        class="mt-0.5 size-4 shrink-0 text-emerald-500"
      />
      <AlertCircle
        v-else-if="item.kind === 'error'"
        class="mt-0.5 size-4 shrink-0 text-destructive"
      />
      <AlertTriangle
        v-else-if="item.kind === 'warning'"
        class="mt-0.5 size-4 shrink-0 text-amber-500"
      />
      <Info v-else class="mt-0.5 size-4 shrink-0 text-sky-500" />
      <span class="flex-1 leading-relaxed break-all select-text">
        {{ item.message }}
      </span>
      <button
        type="button"
        class="mt-0.5 text-muted-foreground hover:text-foreground transition-colors cursor-pointer"
        @click="toast.dismiss(item.id)"
      >
        <X class="size-3.5" />
      </button>
    </div>
  </TransitionGroup>
</template>
