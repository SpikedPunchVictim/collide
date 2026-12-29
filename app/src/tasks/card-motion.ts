// Eases cards that move column, arrive, or leave on the Tasks board (ts-0496-pj). Pure Web Animations API over the
// motion tokens in `index.css` — zero packages, zero delay on DOM updates, skipped under reduced motion, skipped for
// hovered/focused cards, and skipped when more than `MAX_ANIMATED_CHANGES` cards change at once.
import { type RefObject, useEffect, useLayoutEffect, useRef } from 'react'
import { MAX_ANIMATED_CHANGES, prefersReducedMotion, readDurationMs, readEase } from '../lib/motion.ts'
import type { Lane } from './model.ts'

interface Snapshot {
  readonly scope: string
  readonly scrollLeft: number
  readonly scrollTop: number
  readonly winScrollX: number
  readonly winScrollY: number
  readonly cards: Map<string, { readonly rect: DOMRect; readonly column: string }>
}

const activeAnimations = new WeakMap<Element, Animation>()
const activeGhosts = new Set<HTMLDivElement>()

function clearGhosts() {
  for (const ghost of activeGhosts) {
    ghost.remove()
  }
  activeGhosts.clear()
}

function isProtected(el: HTMLElement): boolean {
  if (typeof document !== 'undefined' && document.activeElement === el) return true
  try {
    return el.matches(':hover') || el.matches(':focus-within')
  } catch {
    return false
  }
}

function columnKeyOf(el: HTMLElement): string {
  const column = el.closest('[data-column]')
  return column?.getAttribute('aria-label') ?? ''
}

function spawnGhost(rect: DOMRect, durationMs: number) {
  if (typeof document === 'undefined') return
  if (rect.width <= 0 || rect.height <= 0) return
  if (rect.bottom < 0 || rect.top > window.innerHeight || rect.right < 0 || rect.left > window.innerWidth) return
  const ghost = document.createElement('div')
  ghost.setAttribute('aria-hidden', 'true')
  ghost.className = 'card-out pointer-events-none fixed z-10 rounded-lg border bg-card'
  ghost.style.left = `${rect.left}px`
  ghost.style.top = `${rect.top}px`
  ghost.style.width = `${rect.width}px`
  ghost.style.height = `${rect.height}px`
  document.body.appendChild(ghost)
  activeGhosts.add(ghost)
  let removed = false
  const remove = () => {
    if (removed) return
    removed = true
    activeGhosts.delete(ghost)
    ghost.remove()
  }
  ghost.addEventListener('animationend', remove, { once: true })
  setTimeout(remove, durationMs + 60)
}

function runAnimation(el: HTMLElement, keyframes: Keyframe[], duration: number, easing: string) {
  if (typeof el.animate !== 'function') return
  const prev = activeAnimations.get(el)
  if (prev !== undefined) prev.cancel()
  const anim = el.animate(keyframes, { duration, easing })
  activeAnimations.set(el, anim)
  anim.addEventListener('finish', () => {
    if (activeAnimations.get(el) === anim) activeAnimations.delete(el)
  })
  anim.addEventListener('cancel', () => {
    if (activeAnimations.get(el) === anim) activeAnimations.delete(el)
  })
}

export function useCardMotion(containerRef: RefObject<HTMLDivElement | null>, scopeKey: string, lanes: readonly Lane[]) {
  const snapshotRef = useRef<Snapshot | null>(null)
  // Include a signature of card positions so the effect runs when cards actually change.
  const layoutKey = lanes.map((lane) => `${lane.column.key}:${lane.cards.map((c) => c.slot).join(',')}`).join('|')

  useEffect(() => () => clearGhosts(), [])

  useLayoutEffect(() => {
    const container = containerRef.current
    if (container === null) return

    // Cancel any in-flight WAAPI animations before measuring so we capture untransformed layout rects (r1-A-3 / r1-B-1).
    container.querySelectorAll<HTMLElement>('[data-card]').forEach((el) => {
      const prevAnim = activeAnimations.get(el)
      if (prevAnim !== undefined) {
        prevAnim.cancel()
        activeAnimations.delete(el)
      }
    })

    const nextCards = new Map<string, { readonly rect: DOMRect; readonly column: string }>()
    const nextElements = new Map<string, HTMLElement>()
    container.querySelectorAll<HTMLElement>('[data-card]').forEach((el) => {
      // Primary cards match by `data-card` (task id) so moving columns FLIPs smoothly;
      // dashed copies match by `data-card-slot` so two copies of one task don't collide.
      const key = el.dataset.copy === 'true' ? el.dataset.cardSlot : el.dataset.card
      if (key === undefined || key === '') return
      nextCards.set(key, { rect: el.getBoundingClientRect(), column: columnKeyOf(el) })
      nextElements.set(key, el)
    })

    const winScrollX = typeof window !== 'undefined' ? window.scrollX : 0
    const winScrollY = typeof window !== 'undefined' ? window.scrollY : 0
    const next: Snapshot = {
      scope: scopeKey,
      scrollLeft: container.scrollLeft,
      scrollTop: container.scrollTop,
      winScrollX,
      winScrollY,
      cards: nextCards,
    }
    const prev = snapshotRef.current
    snapshotRef.current = next

    if (prev === null || prev.scope !== scopeKey || prefersReducedMotion()) return

    const scrollDx = next.scrollLeft - prev.scrollLeft + (next.winScrollX - prev.winScrollX)
    const scrollDy = next.scrollTop - prev.scrollTop + (next.winScrollY - prev.winScrollY)

    const moved: { el: HTMLElement; dx: number; dy: number }[] = []
    const entered: HTMLElement[] = []
    const left: DOMRect[] = []

    for (const [slot, info] of nextCards) {
      const el = nextElements.get(slot)!
      const before = prev.cards.get(slot)
      if (before === undefined) {
        entered.push(el)
        continue
      }
      const dx = before.rect.left - info.rect.left - scrollDx
      const dy = before.rect.top - info.rect.top - scrollDy
      if (before.column !== info.column || Math.abs(dx) > 2 || Math.abs(dy) > 2) {
        moved.push({ el, dx, dy })
      }
    }

    for (const [slot, before] of prev.cards) {
      if (!nextCards.has(slot)) left.push(before.rect)
    }

    const totalChanges = moved.length + entered.length + left.length
    if (totalChanges === 0 || totalChanges > MAX_ANIMATED_CHANGES) return

    const moveMs = Math.min(300, readDurationMs('--dur-normal', 200))
    const fastMs = Math.min(300, readDurationMs('--dur-fast', 150))
    const ease = readEase('--ease-out', 'cubic-bezier(0, 0, 0.2, 1)')

    for (const { el, dx, dy } of moved) {
      if (isProtected(el)) continue
      runAnimation(
        el,
        [{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'translate(0px, 0px)' }],
        moveMs,
        ease,
      )
    }

    for (const el of entered) {
      if (isProtected(el)) continue
      runAnimation(
        el,
        [
          { opacity: 0, transform: 'scale(0.97)' },
          { opacity: 1, transform: 'scale(1)' },
        ],
        fastMs,
        ease,
      )
    }

    if (Math.abs(scrollDx) <= 2 && Math.abs(scrollDy) <= 2) {
      for (const rect of left) {
        spawnGhost(rect, fastMs)
      }
    }
  }, [containerRef, scopeKey, layoutKey])
}
