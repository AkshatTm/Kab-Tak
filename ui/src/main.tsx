import { QueryClientProvider } from '@tanstack/react-query'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import KabTheme from './theme/mode'
import App from './App.tsx'
import { makeQueryClient } from './queryClient'

const queryClient = makeQueryClient()

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <KabTheme>
        <App />
      </KabTheme>
    </QueryClientProvider>
  </StrictMode>,
)
