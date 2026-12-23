import { defineTheme } from '@astryxdesign/core/theme'

const slate = (l: number) => `oklch(${l} 0.015 250)`
const paper = (l: number) => `oklch(${l} 0.006 90)`
const amber = 'oklch(0.81 0.11 75)'

export const kabTheme = defineTheme({
  name: 'kabtak',
  typography: {
    scale: { base: 14, ratio: 1.2 },
    body: { family: 'Schibsted Grotesk Variable', fallbacks: '"Segoe UI Variable Text", "Segoe UI", system-ui, "Nirmala UI", sans-serif' },
    heading: { family: 'Schibsted Grotesk Variable', fallbacks: '"Segoe UI Variable Display", "Segoe UI", system-ui, "Nirmala UI", sans-serif' },
  },
  tokens: {
    '--color-background-body': [paper(0.965), slate(0.21)],
    '--color-background-surface': [paper(0.99), slate(0.255)],
    '--color-background-card': [paper(0.99), slate(0.255)],
    '--color-background-popover': [paper(0.995), slate(0.28)],
    '--color-background-muted': [paper(0.93), slate(0.31)],
    '--color-border': [paper(0.87), slate(0.36)],
    '--color-border-emphasized': [paper(0.72), slate(0.48)],
    '--color-border-control': ['oklch(0.6 0.02 250)', 'oklch(0.58 0.022 250)'],
    '--color-text-primary': [slate(0.26), 'oklch(0.93 0.008 90)'],
    '--color-text-secondary': [slate(0.46), 'oklch(0.76 0.014 250)'],
    '--color-text-accent': ['oklch(0.49 0.1 65)', amber],
    '--color-icon-accent': ['oklch(0.49 0.1 65)', amber],
    '--color-accent': [amber, amber],
    '--color-accent-muted': ['oklch(0.81 0.11 75 / 0.25)', 'oklch(0.81 0.11 75 / 0.2)'],
    '--color-on-accent': ['oklch(0.23 0.035 75)', 'oklch(0.23 0.035 75)'],
    '--color-error': ['oklch(0.5 0.15 22)', 'oklch(0.8 0.095 20)'],
    '--color-text-error': ['oklch(0.48 0.15 22)', 'oklch(0.8 0.095 20)'],
    '--color-warning': ['oklch(0.52 0.12 300)', 'oklch(0.8 0.085 300)'],
    '--color-text-warning': ['oklch(0.48 0.12 300)', 'oklch(0.8 0.085 300)'],
    '--color-track': [paper(0.87), slate(0.36)],
  },
})
