import { defineConfig } from 'vite'

export default defineConfig({
  build: {
    rollupOptions: {
      // privacy.html is a page of its own, so it needs the built styles and script too.
      input: ['index.html', 'privacy.html'],
    },
  },
})
