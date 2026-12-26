import { defineConfig } from 'vite'
import vercel from '../vercel.json' with { type: 'json' }

// Server menolak POST bila Origin beda dengan Host, jadi Host jangan diganti.
const proxy = { '/api': { target: 'http://127.0.0.1:3000', changeOrigin: false } }

export default defineConfig({
  server: { proxy },
  preview: {
    proxy,
    // Header produksi dipakai juga di sini, supaya uji gagal bila hasil build melanggar CSP.
    headers: Object.fromEntries(vercel.headers[0].headers.map((h) => [h.key, h.value])),
  },
})
