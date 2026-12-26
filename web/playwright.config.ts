import { defineConfig } from '@playwright/test'

export default defineConfig({
  testDir: 'e2e',
  workers: 1,
  // Pelaksana lain membangun di mesin yang sama; mengecilkan foto dan unggah bisa lebih dari 5 detik.
  expect: { timeout: 20_000 },
  use: { baseURL: 'http://localhost:4173', channel: 'msedge' },
  webServer: [
    {
      command: `"${process.env.LOKAL_BIN ?? '../target/debug/lokal'}"`,
      url: 'http://127.0.0.1:3000/api/sehat',
      // Server milik orang lain bisa saja menyalakan AI, jadi tidak dipakai ulang.
      reuseExistingServer: false,
      env: {
        AI_AKTIF: '0',
        GEMINI_API_KEY: '',
        DATABASE_URL: 'postgres://postgres@127.0.0.1:5433/penagih',
      },
    },
    { command: 'npx vite preview --strictPort', url: 'http://localhost:4173', reuseExistingServer: false },
  ],
})
