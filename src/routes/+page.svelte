<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { exit } from '@tauri-apps/plugin-process';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import UsageSection from '$lib/components/UsageSection.svelte';
  import { type UsageData, getColorForPercent, getTimeElapsedPercent } from '$lib/types';
  import {
    fetchUsageData,
    updateTrayLabel,
    updateTrayIcon,
    listenForRefreshRequests,
    openLoginWindow,
    listenForLoginSuccess,
  } from '$lib/services/usageFetcher';
  import { checkAndNotify, resetNotificationFlags } from '$lib/utils/notifications';
  import { initAutostart } from '$lib/services/autostart';

  const REFRESH_INTERVAL = 5 * 60 * 1000; // 5 minutes

  let usageData: UsageData = $state({
    sessionPercent: 0,
    sessionResetTime: '',
    weeklyAllModelsPercent: 0,
    weeklyAllModelsReset: '',
    weeklySonnetPercent: 0,
    weeklySonnetReset: '',
    extraSpent: null,
    extraLimit: null,
    extraBalance: null,
    extraPercent: null,
    extraReset: null,
    lastUpdated: new Date(),
    error: null,
    isLoading: true,
    isLoggedIn: true,
  });

  let hasLoadedOnce = $state(false);
  let isRefreshing = $state(false);

  let refreshInterval: ReturnType<typeof setInterval> | null = null;
  let unlistenRefresh: (() => void) | null = null;
  let unlistenLogin: (() => void) | null = null;
  let unlistenFocus: (() => void) | null = null;
  let previousResetTime = '';

  async function handleLogin() {
    await openLoginWindow();
  }

  function formatLastUpdated(date: Date): string {
    return date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  }

  async function refresh() {
    if (!hasLoadedOnce) {
      usageData.isLoading = true;
    }
    isRefreshing = true;
    usageData.error = null;

    try {
      const result = await fetchUsageData();

      if (result.success && result.data) {
        if (previousResetTime && result.data.sessionResetTime !== previousResetTime) {
          resetNotificationFlags();
        }
        previousResetTime = result.data.sessionResetTime || '';

        usageData = {
          ...usageData,
          ...result.data,
          lastUpdated: new Date(),
          isLoading: false,
          isLoggedIn: true,
          error: null,
        };
        hasLoadedOnce = true;

        const weeklyPct = usageData.weeklyAllModelsPercent;
        const color = getColorForPercent(weeklyPct);
        await updateTrayLabel(`${weeklyPct}% weekly`);
        await updateTrayIcon(weeklyPct, color);

        await checkAndNotify(usageData.sessionPercent, usageData.sessionResetTime);
      } else {
        usageData.isLoading = false;
        if (result.isLoggedIn === false) {
          usageData.isLoggedIn = false;
          usageData.error = 'Not logged in to Claude.';
          await updateTrayLabel('?');
        } else {
          usageData.error = result.error || 'Failed to fetch usage data';
        }
      }
    } catch (err) {
      usageData.isLoading = false;
      usageData.error = `Error: ${err}`;
    } finally {
      isRefreshing = false;
    }
  }

  async function quit() {
    await exit(0);
  }

  onMount(async () => {
    await initAutostart();
    await refresh();
    refreshInterval = setInterval(refresh, REFRESH_INTERVAL);
    unlistenRefresh = await listenForRefreshRequests(refresh);
    unlistenLogin = await listenForLoginSuccess(async () => {
      await refresh();
    });

    const appWindow = getCurrentWindow();
    unlistenFocus = await appWindow.onFocusChanged(({ payload: focused }) => {
      if (!focused) {
        appWindow.hide();
      }
    });
  });

  onDestroy(() => {
    if (refreshInterval) clearInterval(refreshInterval);
    if (unlistenRefresh) unlistenRefresh();
    if (unlistenLogin) unlistenLogin();
    if (unlistenFocus) unlistenFocus();
  });
</script>

<div class="popup">
  <header class="header">
    <span class="brand">Claude Usage</span>
  </header>

  <main class="content">
    {#if usageData.isLoading}
      <div class="state-msg">
        <span class="spinner"></span>
        <span>Loading...</span>
      </div>
    {:else if !usageData.isLoggedIn}
      <div class="state-msg">
        <span>Not logged in.</span>
        <button class="login-btn" onclick={handleLogin}>Sign in</button>
      </div>
    {:else if usageData.error}
      <div class="state-msg error">
        <span>{usageData.error}</span>
      </div>
    {:else}
      <UsageSection
        title="Session"
        percent={usageData.sessionPercent}
        resetTime={usageData.sessionResetTime}
        color={getColorForPercent(usageData.sessionPercent)}
        timeElapsedPercent={getTimeElapsedPercent(usageData.sessionResetTime)}
      />

      <UsageSection
        title="Weekly / All Models"
        percent={usageData.weeklyAllModelsPercent}
        resetTime={usageData.weeklyAllModelsReset}
        color={getColorForPercent(usageData.weeklyAllModelsPercent)}
      />

      <UsageSection
        title="Weekly / Sonnet"
        percent={usageData.weeklySonnetPercent}
        resetTime={usageData.weeklySonnetReset}
        color={getColorForPercent(usageData.weeklySonnetPercent)}
      />

      {#if usageData.extraSpent !== null}
        <div class="extra">
          <div class="extra-head">
            <span class="extra-title">EXTRA USAGE</span>
            <span class="extra-reset">{usageData.extraReset}</span>
          </div>
          <div class="extra-rows">
            <div class="extra-row">
              <span class="extra-label">Spent</span>
              <span class="extra-val">${usageData.extraSpent?.toFixed(2)} <span class="dim">/ ${usageData.extraLimit?.toFixed(2)}</span></span>
            </div>
            <div class="extra-row">
              <span class="extra-label">Balance</span>
              <span class="extra-val green">${usageData.extraBalance?.toFixed(2)}</span>
            </div>
          </div>
          {#if usageData.extraPercent !== null}
            <div class="extra-bar-row">
              <span class="extra-pct">{usageData.extraPercent}%</span>
              <div class="extra-track">
                <div class="extra-fill" style="width: {Math.min(usageData.extraPercent ?? 0, 100)}%;"></div>
              </div>
            </div>
          {/if}
        </div>
      {/if}
    {/if}
  </main>

  <footer class="foot">
    <span class="updated">
      {#if isRefreshing}
        Refreshing...
      {:else}
        {formatLastUpdated(usageData.lastUpdated)}
      {/if}
    </span>
    <div class="foot-actions">
      <button class="foot-btn" class:spin={isRefreshing} onclick={refresh} title="Refresh" disabled={isRefreshing}>
        &#x21bb;
      </button>
      <button class="foot-btn quit" onclick={quit}>Quit</button>
    </div>
  </footer>
</div>

<style>
  @import url('https://fonts.googleapis.com/css2?family=DM+Sans:wght@400;500;600;700&display=swap');

  :global(*) {
    margin: 0;
    padding: 0;
    box-sizing: border-box;
  }

  :global(body) {
    font-family: 'DM Sans', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
    font-size: 13px;
    line-height: 1.5;
    color: #d4d4d8;
    background-color: #141416;
    -webkit-font-smoothing: antialiased;
    overflow: hidden;
  }

  .popup {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
  }

  .header {
    padding: 18px 20px 14px;
  }

  .brand {
    font-size: 14px;
    font-weight: 700;
    color: #fff;
    letter-spacing: -0.3px;
  }

  .content {
    flex: 1;
    padding: 0 20px;
    overflow-y: auto;
    scrollbar-width: none;
  }

  .content::-webkit-scrollbar {
    display: none;
  }

  /* States */
  .state-msg {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    padding: 40px 16px;
    color: #71717a;
    font-size: 13px;
    text-align: center;
  }

  .state-msg.error {
    color: #f87171;
  }

  .spinner {
    width: 16px;
    height: 16px;
    border: 2px solid #2a2a2e;
    border-top-color: #71717a;
    border-radius: 50%;
    animation: spin 0.7s linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .login-btn {
    padding: 8px 20px;
    background: #fff;
    border: none;
    color: #141416;
    font-family: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    letter-spacing: 0.3px;
  }

  .login-btn:hover {
    background: #e4e4e7;
  }

  /* Extra usage */
  .extra {
    padding: 14px 0;
    border-bottom: 1px solid #222225;
  }

  .extra-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    margin-bottom: 10px;
  }

  .extra-title {
    font-size: 12px;
    font-weight: 600;
    color: #e4e4e7;
    letter-spacing: 0.5px;
  }

  .extra-reset {
    font-family: 'Consolas', 'SF Mono', 'Menlo', monospace;
    font-size: 11px;
    color: #6b6b70;
  }

  .extra-rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-bottom: 10px;
  }

  .extra-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .extra-label {
    font-size: 12px;
    color: #6b6b70;
  }

  .extra-val {
    font-family: 'Consolas', 'SF Mono', 'Menlo', monospace;
    font-size: 12px;
    color: #d4d4d8;
    font-weight: 500;
  }

  .extra-val .dim {
    color: #52525b;
  }

  .extra-val.green {
    color: #4ade80;
  }

  .extra-bar-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .extra-pct {
    font-family: 'Consolas', 'SF Mono', 'Menlo', monospace;
    font-size: 12px;
    font-weight: 700;
    min-width: 36px;
    text-align: right;
    color: #a78bfa;
  }

  .extra-track {
    flex: 1;
    height: 6px;
    background-color: #2a2a2e;
    overflow: hidden;
  }

  .extra-fill {
    height: 100%;
    background-color: #a78bfa;
    transition: width 0.4s ease-out;
  }

  /* Footer */
  .foot {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 12px 20px;
    border-top: 1px solid #222225;
    background: #19191c;
  }

  .updated {
    font-family: 'Consolas', 'SF Mono', 'Menlo', monospace;
    font-size: 11px;
    color: #52525b;
  }

  .foot-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .foot-btn {
    padding: 5px 10px;
    background: transparent;
    border: 1px solid #2a2a2e;
    color: #71717a;
    font-family: inherit;
    font-size: 12px;
    cursor: pointer;
    transition: color 0.15s, border-color 0.15s;
  }

  .foot-btn:hover:not(:disabled) {
    color: #d4d4d8;
    border-color: #3f3f46;
  }

  .foot-btn:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }

  .foot-btn.spin {
    animation: spin 0.7s linear infinite;
  }

  .foot-btn.quit:hover {
    color: #f87171;
    border-color: #7f1d1d;
  }

  /* Light mode */
  @media (prefers-color-scheme: light) {
    :global(body) {
      color: #3f3f46;
      background-color: #fafafa;
    }

    .brand {
      color: #18181b;
    }

    .extra {
      border-bottom-color: #eee;
    }

    .extra-title {
      color: #1a1a1a;
    }

    .extra-reset, .extra-label {
      color: #999;
    }

    .extra-val {
      color: #3f3f46;
    }

    .extra-val .dim {
      color: #a1a1aa;
    }

    .extra-track {
      background-color: #e0e0e0;
    }

    .foot {
      border-top-color: #eee;
      background: #f5f5f5;
    }

    .updated {
      color: #a1a1aa;
    }

    .foot-btn {
      border-color: #e0e0e0;
      color: #a1a1aa;
    }

    .foot-btn:hover:not(:disabled) {
      color: #3f3f46;
      border-color: #d4d4d8;
    }

    .login-btn {
      background: #18181b;
      color: #fff;
    }

    .login-btn:hover {
      background: #3f3f46;
    }
  }
</style>
