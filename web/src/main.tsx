import { createRoot } from 'react-dom/client'
import { App } from './App'
import { MEREK } from './merek'
import './gaya.css'

document.title = MEREK
createRoot(document.getElementById('akar')!).render(<App />)
