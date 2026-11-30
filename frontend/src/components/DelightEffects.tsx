import React, { useEffect, useMemo, useState } from 'react'
import { Flame } from 'lucide-react'

const WASHI_CONFETTI_COLORS = [
  '#d94436', // vermilion
  '#2e7d5b', // matcha
  '#2b4c7e', // indigo
  '#d97706', // amber
  '#f472b6', // sakura
  '#f59e0b', // gold
] as const

type ConfettiShape = 'petal' | 'rect' | 'dot'

interface ConfettiParticle {
  id: number
  dx: number
  dy: number
  rot: number
  delay: number
  duration: number
  width: number
  height: number
  color: string
  shape: ConfettiShape
}

interface ConfettiStyle extends React.CSSProperties {
  '--dx': string
  '--dy': string
  '--rot': string
  '--delay': string
  '--duration': string
}

function createSeededRandom(seed: number): () => number {
  let state = (seed ^ 0x9e3779b9) >>> 0
  return () => {
    state = (state + 0x6d2b79f5) >>> 0
    let t = Math.imul(state ^ (state >>> 15), 1 | state)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

export interface ConfettiBurstProps {
  burstKey: number
  variant?: 'celebration' | 'sparkle'
  className?: string
}

export const ConfettiBurst: React.FC<ConfettiBurstProps> = ({
  burstKey,
  variant = 'celebration',
  className = '',
}) => {
  const [activeKey, setActiveKey] = useState<number | null>(
    burstKey > 0 ? burstKey : null
  )

  useEffect(() => {
    if (burstKey <= 0) {
      setActiveKey(null)
      return
    }
    setActiveKey(burstKey)
    const timer = window.setTimeout(() => {
      setActiveKey((current) => (current === burstKey ? null : current))
    }, 1350)
    return () => window.clearTimeout(timer)
  }, [burstKey])

  const particles = useMemo<ConfettiParticle[]>(() => {
    if (activeKey === null || activeKey <= 0) return []

    const isCelebration = variant === 'celebration'
    const count = isCelebration ? 26 : 14
    const rand = createSeededRandom(activeKey * 7919 + (isCelebration ? 131 : 257))
    const shapes: ConfettiShape[] = ['petal', 'rect', 'dot']

    return Array.from({ length: count }, (_, idx) => {
      const baseAngle = (idx / count) * Math.PI * 2
      const jitter = (rand() - 0.5) * (isCelebration ? 0.42 : 0.35)
      const angle = baseAngle + jitter

      const distance = isCelebration
        ? 72 + rand() * 98
        : 28 + rand() * 48

      const dx = Math.cos(angle) * distance
      const dyBias = isCelebration ? -26 : -10
      const dy = Math.sin(angle) * distance * (isCelebration ? 0.85 : 0.9) + dyBias

      const shape = shapes[Math.floor(rand() * shapes.length)]
      const color =
        WASHI_CONFETTI_COLORS[
          Math.floor(rand() * WASHI_CONFETTI_COLORS.length)
        ]

      let width = 7
      let height = 7
      if (shape === 'petal') {
        width = isCelebration ? 7 + rand() * 4 : 6 + rand() * 3
        height = isCelebration ? 10 + rand() * 5 : 8 + rand() * 3
      } else if (shape === 'rect') {
        width = isCelebration ? 5 + rand() * 4 : 4 + rand() * 3
        height = isCelebration ? 9 + rand() * 5 : 7 + rand() * 3
      } else {
        const size = isCelebration ? 5 + rand() * 4 : 4 + rand() * 3
        width = size
        height = size
      }

      const rot = (rand() > 0.5 ? 1 : -1) * (120 + rand() * 260)
      const delay = Math.round(rand() * (isCelebration ? 110 : 60))
      const duration = Math.round(
        isCelebration ? 980 + rand() * 240 : 950 + rand() * 190
      )

      return {
        id: idx,
        dx: Math.round(dx * 10) / 10,
        dy: Math.round(dy * 10) / 10,
        rot: Math.round(rot),
        delay,
        duration,
        width: Math.round(width * 10) / 10,
        height: Math.round(height * 10) / 10,
        color,
        shape,
      }
    })
  }, [activeKey, variant])

  if (activeKey === null || particles.length === 0) {
    return null
  }

  return (
    <div
      key={activeKey}
      aria-hidden="true"
      className={`pointer-events-none absolute inset-0 overflow-visible z-30 ${className}`.trim()}
    >
      {particles.map((p) => {
        const borderRadius =
          p.shape === 'petal'
            ? '65% 35% 60% 40% / 55% 45% 55% 45%'
            : p.shape === 'dot'
              ? '9999px'
              : '2px'

        const style: ConfettiStyle = {
          left: '50%',
          top: '50%',
          width: `${p.width}px`,
          height: `${p.height}px`,
          marginLeft: `${-p.width / 2}px`,
          marginTop: `${-p.height / 2}px`,
          backgroundColor: p.color,
          borderRadius,
          '--dx': `${p.dx}px`,
          '--dy': `${p.dy}px`,
          '--rot': `${p.rot}deg`,
          '--delay': `${p.delay}ms`,
          '--duration': `${p.duration}ms`,
        }

        return (
          <span
            key={p.id}
            className="animate-confetti-piece absolute block shadow-xs"
            style={style}
          />
        )
      })}
    </div>
  )
}

const REWARD_TONE_STYLES: Record<
  NonNullable<FloatingRewardProps['tone']>,
  { color: string; backgroundColor: string; borderColor: string }
> = {
  matcha: {
    color: 'var(--accent-matcha)',
    backgroundColor: 'var(--accent-matcha-soft)',
    borderColor: 'color-mix(in srgb, var(--accent-matcha) 35%, transparent)',
  },
  amber: {
    color: 'var(--accent-amber)',
    backgroundColor: 'var(--accent-amber-soft)',
    borderColor: 'color-mix(in srgb, var(--accent-amber) 35%, transparent)',
  },
  vermilion: {
    color: 'var(--accent-vermilion)',
    backgroundColor: 'var(--accent-vermilion-soft)',
    borderColor: 'color-mix(in srgb, var(--accent-vermilion) 35%, transparent)',
  },
  indigo: {
    color: 'var(--accent-indigo)',
    backgroundColor: 'var(--accent-indigo-soft)',
    borderColor: 'color-mix(in srgb, var(--accent-indigo) 35%, transparent)',
  },
  pink: {
    color: 'var(--wk-pink)',
    backgroundColor: 'var(--wk-pink-soft)',
    borderColor: 'color-mix(in srgb, var(--wk-pink) 35%, transparent)',
  },
}

export interface FloatingRewardProps {
  rewardKey: number
  label: string
  tone?: 'matcha' | 'amber' | 'vermilion' | 'indigo' | 'pink'
}

export const FloatingReward: React.FC<FloatingRewardProps> = ({
  rewardKey,
  label,
  tone = 'matcha',
}) => {
  const [activeKey, setActiveKey] = useState<number | null>(
    rewardKey > 0 ? rewardKey : null
  )

  useEffect(() => {
    if (rewardKey <= 0) {
      setActiveKey(null)
      return
    }
    setActiveKey(rewardKey)
    const timer = window.setTimeout(() => {
      setActiveKey((current) => (current === rewardKey ? null : current))
    }, 1000)
    return () => window.clearTimeout(timer)
  }, [rewardKey])

  if (activeKey === null || !label) {
    return null
  }

  const toneStyle = REWARD_TONE_STYLES[tone]

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none select-none absolute left-1/2 top-0 -translate-x-1/2 -translate-y-1/2 z-30"
    >
      <span
        key={activeKey}
        className="animate-float-up inline-flex items-center whitespace-nowrap rounded-full border px-2.5 py-0.5 text-xs font-bold tracking-tight shadow-sm"
        style={toneStyle}
      >
        {label}
      </span>
    </div>
  )
}

const HANKO_TONE_STYLES: Record<
  NonNullable<HankoStampProps['tone']>,
  { color: string; backgroundColor: string; borderColor: string }
> = {
  vermilion: {
    color: 'var(--accent-vermilion)',
    backgroundColor: 'var(--accent-vermilion-soft)',
    borderColor: 'var(--accent-vermilion)',
  },
  matcha: {
    color: 'var(--accent-matcha)',
    backgroundColor: 'var(--accent-matcha-soft)',
    borderColor: 'var(--accent-matcha)',
  },
  amber: {
    color: 'var(--accent-amber)',
    backgroundColor: 'var(--accent-amber-soft)',
    borderColor: 'var(--accent-amber)',
  },
}

const HANKO_SIZE_CLASSES: Record<
  NonNullable<HankoStampProps['size']>,
  { outer: string; inner: string; kanji: string; sublabel: string }
> = {
  sm: {
    outer: 'w-12 h-12 p-[2.5px] border-2 rounded-full',
    inner: 'border rounded-full',
    kanji: 'text-base leading-none',
    sublabel: 'text-[10px] mt-1',
  },
  md: {
    outer: 'w-16 h-16 p-[3px] border-2 rounded-full',
    inner: 'border rounded-full',
    kanji: 'text-xl leading-none',
    sublabel: 'text-[11px] mt-1.5',
  },
  lg: {
    outer: 'w-20 h-20 p-[3.5px] border-[2.5px] rounded-full',
    inner: 'border-[1.5px] rounded-full',
    kanji: 'text-2xl leading-none',
    sublabel: 'text-xs mt-1.5',
  },
}

export interface HankoStampProps {
  kanji: string
  sublabel?: string
  tone?: 'vermilion' | 'matcha' | 'amber'
  size?: 'sm' | 'md' | 'lg'
}

export const HankoStamp: React.FC<HankoStampProps> = ({
  kanji,
  sublabel,
  tone = 'vermilion',
  size = 'md',
}) => {
  const toneStyle = HANKO_TONE_STYLES[tone]
  const sizeClass = HANKO_SIZE_CLASSES[size]

  return (
    <div className="inline-flex flex-col items-center select-none">
      <div
        className={`animate-hanko-stamp inline-flex items-center justify-center shadow-xs ${sizeClass.outer}`}
        style={{
          color: toneStyle.color,
          backgroundColor: toneStyle.backgroundColor,
          borderColor: toneStyle.borderColor,
        }}
      >
        <div
          className={`w-full h-full flex items-center justify-center ${sizeClass.inner}`}
          style={{ borderColor: toneStyle.borderColor }}
        >
          <span className={`font-jp font-bold tracking-tight ${sizeClass.kanji}`}>
            {kanji}
          </span>
        </div>
      </div>
      {sublabel ? (
        <span
          className={`font-semibold tracking-wide uppercase ${sizeClass.sublabel}`}
          style={{ color: toneStyle.color }}
        >
          {sublabel}
        </span>
      ) : null}
    </div>
  )
}

export interface ComboBadgeProps {
  combo: number
  label?: string
}

export const ComboBadge: React.FC<ComboBadgeProps> = ({
  combo,
  label = 'combo',
}) => {
  if (combo < 2) {
    return null
  }

  const isHot = combo >= 5

  return (
    <span
      key={combo}
      className="animate-pop inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-xs font-bold tracking-tight select-none"
      style={{
        color: isHot ? 'var(--accent-vermilion)' : 'var(--accent-amber)',
        backgroundImage: isHot
          ? 'linear-gradient(135deg, var(--accent-vermilion-soft), var(--accent-amber-soft))'
          : 'linear-gradient(135deg, var(--accent-amber-soft), var(--accent-vermilion-soft))',
        borderColor: isHot
          ? 'color-mix(in srgb, var(--accent-vermilion) 32%, transparent)'
          : 'color-mix(in srgb, var(--accent-amber) 35%, transparent)',
      }}
    >
      <Flame
        className={`w-3.5 h-3.5 shrink-0 ${combo >= 3 ? 'animate-flame' : ''}`.trim()}
        aria-hidden="true"
      />
      <span>
        {combo}×{label ? ` ${label}` : ''}
      </span>
    </span>
  )
}
