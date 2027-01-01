import { createRouter, createWebHistory } from 'vue-router'
import { isAuthenticated, restoreCredentials, setUnauthorizedHandler, setConnectionErrorHandler, setStaleListHandler } from '@/api/client'
import { refusedQuery } from '@/lib/loginProblem'
import { leaveStaleGame } from '@/lib/staleGame'
import LoginView from '@/views/LoginView.vue'
import DashboardView from '@/views/DashboardView.vue'
import PlatformView from '@/views/PlatformView.vue'
import BrowseView from '@/views/BrowseView.vue'
import FileManagerView from '@/views/FileManagerView.vue'

const router = createRouter({
  history: createWebHistory(),
  scrollBehavior(_to, _from, savedPosition) {
    return savedPosition ?? { top: 0 }
  },
  routes: [
    { path: '/', name: 'login', component: LoginView },
    { path: '/dashboard/:tab?', name: 'dashboard', component: DashboardView, props: true },
    { path: '/browse/collections', name: 'collections', component: () => import('@/views/CollectionsView.vue') },
    { path: '/tools/readable-formats', name: 'readable-formats', component: () => import('@/views/ReadableFormatsView.vue') },
    { path: '/tools/year-review', name: 'year-review', component: () => import('@/views/YearReviewView.vue') },
    { path: '/tools/game-batch', name: 'game-batch', component: () => import('@/views/BatchGamesView.vue') },
    { path: '/tools/game-pictures', name: 'game-pictures', component: () => import('@/views/GamePicturesView.vue') },
    { path: '/tools/files', name: 'tools-files', component: FileManagerView },
    { path: '/tools/themes', name: 'themes', component: () => import('@/views/ThemesView.vue') },
    { path: '/tools/boot-logo', name: 'boot-logo', component: () => import('@/views/BootLogoView.vue') },
    { path: '/platform/GBAV', redirect: '/platform/GBA/video' },
    { path: '/platform/:tag', name: 'platform', component: PlatformView, props: true },
    {
      path: '/platform/:tag/bios',
      name: 'platform-bios',
      component: PlatformView,
      props: route => ({ tag: route.params.tag, tab: 'bios' }),
    },
    {
      path: '/platform/:tag/video',
      name: 'platform-video',
      component: PlatformView,
      props: route => ({ tag: route.params.tag, tab: 'video' }),
    },
    {
      path: '/platform/:tag/bezels',
      name: 'platform-bezels',
      component: PlatformView,
      props: route => ({ tag: route.params.tag, tab: 'bezels' }),
    },
    {
      path: '/platform/:tag/game/:id/guides/:file',
      name: 'guide-view',
      component: () => import('@/views/GuideViewer.vue'),
      props: true,
    },
    {
      path: '/platform/:tag/game/:id/:tab?',
      name: 'game',
      component: () => import('@/views/GameDetailView.vue'),
      props: true,
    },
    { path: '/browse/:resource/:tag', name: 'browse', component: BrowseView, props: true },
    { path: '/browse/:resource', name: 'browse-flat', component: BrowseView, props: true },
    { path: '/view', name: 'file-view', component: () => import('@/views/FileViewer.vue'), props: route => ({ ...route.query }) },
    { path: '/:pathMatch(.*)*', name: 'not-found', redirect: { name: 'dashboard' } },
  ],
})

router.beforeEach((to) => {
  if (to.name !== 'login' && !isAuthenticated()) {
    if (!restoreCredentials()) {
      return { name: 'login', query: { redirect: to.fullPath } }
    }
  }
})

setUnauthorizedHandler((why) => {
  const current = router.currentRoute.value
  if (current.name === 'login') return
  router.push({ name: 'login', query: refusedQuery(why, current.fullPath) })
})

setConnectionErrorHandler(() => {
  const current = router.currentRoute.value
  if (current.name === 'login') return
  router.push({ name: 'login', query: { error: 'connection', redirect: current.fullPath } })
})

setStaleListHandler(leaveStaleGame(router))

export default router
