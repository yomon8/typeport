import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './e2e',
  testMatch: '**/*.e2e.ts',
  workers: 1,
  timeout: 20000,
  use: {
    browserName: 'chromium',
    isMobile: true,
    hasTouch: true,
    viewport: { width: 384, height: 854 },
    colorScheme: 'light',
  },
});
