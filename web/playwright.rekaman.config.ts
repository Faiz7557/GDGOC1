import dasar from './playwright.config'

// Server yang sama dengan balasan AI rekaman; port 3000 tetap, jadi harus run terpisah.
process.env.UJI_REKAMAN = '1'
const [lokal, vite] = dasar.webServer as any[]

export default {
  ...dasar,
  testMatch: 'agen.spec.ts',
  webServer: [{ ...lokal, env: { ...lokal.env, AI_REKAMAN: '1' } }, vite],
}
