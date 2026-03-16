import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import App from './App.tsx'

const themeColor = '#0b1422'

let themeColorMeta = document.querySelector('meta[name="theme-color"]')
if (!themeColorMeta) {
  themeColorMeta = document.createElement('meta')
  themeColorMeta.setAttribute('name', 'theme-color')
  document.head.appendChild(themeColorMeta)
}
themeColorMeta.setAttribute('content', themeColor)

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
