import { QueryClientProvider } from '@tanstack/react-query'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import MiniTimer from './components/MiniTimer'
import './index.css'
import KabTheme from './theme/mode'
import { makeQueryClient } from './queryClient'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={makeQueryClient()}>
      <KabTheme>
        <MiniTimer />
      </KabTheme>
    </QueryClientProvider>
  </StrictMode>,
)
