<script setup lang="ts">
import { ref } from 'vue'
import Modal from '@/components/ui/Modal.vue'
import Input from '@/components/ui/Input.vue'
import Button from '@/components/ui/Button.vue'

const props = defineProps<{
  currentName: string
}>()

const emit = defineEmits<{
  rename: [name: string]
  close: []
}>()

const name = ref(props.currentName)
/** Asked once: a second one would be about a name the game no longer has. */
const sent = ref(false)

function submit() {
  const trimmed = name.value.trim()
  if (sent.value || !trimmed || trimmed === props.currentName) return
  sent.value = true
  emit('rename', trimmed)
}
</script>

<template>
  <Modal :title="$t('common.rename')" @close="$emit('close')">
    <Input
      v-model="name"
      :placeholder="$t('dialogs.name')"
      @keydown.enter="submit"
    />
    <template #footer>
      <Button variant="ghost" @click="$emit('close')">{{ $t('common.cancel') }}</Button>
      <Button :disabled="sent || !name.trim() || name.trim() === props.currentName" @click="submit">{{ $t('common.rename') }}</Button>
    </template>
  </Modal>
</template>
