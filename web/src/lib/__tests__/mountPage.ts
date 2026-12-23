import { createRenderer, defineComponent, h, reactive, ssrContextKey, type Component } from 'vue'
import { createMemoryHistory, createRouter, type RouteRecordRaw } from 'vue-router'
import { vi } from 'vitest'
import { i18n } from '@/i18n'

/** Nothing is drawn: the component lives for real, with its props, its route and its asks to the console. */
const { createApp } = createRenderer<object, object>({
  createElement: () => ({}),
  createText: () => ({}),
  createComment: () => ({}),
  setText: () => {},
  setElementText: () => {},
  parentNode: () => ({}),
  nextSibling: () => null,
  patchProp: () => {},
  insert: () => {},
  remove: () => {},
})

/** What a component keeps for its template: its actions, called as its buttons do, and what it shows. */
type Inside = Record<string, any>

/** Mounts a component at `path`, on the first of `routes`. `at` is the address the user is now at. */
export async function mountPage(page: Component, routes: RouteRecordRaw[], path: string, fixed?: Record<string, unknown>) {
  const nothing = { addEventListener: () => {}, removeEventListener: () => {} }
  vi.stubGlobal('document', nothing)
  vi.stubGlobal('window', nothing)
  const router = createRouter({ history: createMemoryHistory(), routes })
  await router.push(path)
  let inside: { $: { setupState: Inside } } | undefined
  const props: Record<string, unknown> = reactive({ ...fixed })
  const app = createApp(defineComponent(() => () => {
    const { name, params } = router.currentRoute.value
    if (name !== routes[0]!.name) return h('elsewhere')
    return h(page, { ...params, ...props, ref: (el: unknown) => { inside = (el as typeof inside) ?? inside } })
  }))
  app.config.warnHandler = () => {}
  // The tests build components as a server would: they ask for this.
  app.provide(ssrContextKey, {})
  app.use(router).use(i18n)
  app.mount({})
  await settled()
  return {
    router,
    props,
    act: async (name: string, ...args: unknown[]) => {
      await inside!.$.setupState[name](...args)
      await settled()
    },
    inside: () => inside!.$.setupState,
    at: () => router.currentRoute.value.fullPath,
    close: () => app.unmount(),
  }
}

/** Lets every answer already on its way arrive. */
export async function settled() {
  for (let i = 0; i < 20; i++) await new Promise((r) => setImmediate(r))
}
