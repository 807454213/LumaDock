import {defineConfig} from 'vite'
import tailwindcss from '@tailwindcss/vite'
import {fileURLToPath} from 'node:url'
const source = name => fileURLToPath(new URL(`./src/${name}`, import.meta.url))
export default defineConfig({
  base: './',
  plugins: [tailwindcss()],
  esbuild: { jsx: 'automatic' },
  resolve: { alias: {
    '@': source(''),
    '#preview-icons': source(process.env.LUMA_PUBLIC_BUILD === '1' ? 'public-previews.mjs' : 'local-previews.mjs'),
  } },
})
