<script lang="ts">
  import UsageBar from './UsageBar.svelte';
  import type { UsageColor } from '$lib/types';

  interface Props {
    title: string;
    percent: number;
    resetTime: string;
    color: UsageColor;
    timeElapsedPercent?: number;
  }

  let { title, percent, resetTime, color, timeElapsedPercent }: Props = $props();
</script>

<div class="section">
  <div class="section-head">
    <span class="title">{title}</span>
    <span class="reset">{resetTime}</span>
  </div>
  <UsageBar {percent} {color} />
  {#if timeElapsedPercent !== undefined}
    <div class="time-row">
      <span class="time-pct">{timeElapsedPercent}%</span>
      <div class="time-track">
        <div
          class="time-fill"
          style="width: {Math.min(timeElapsedPercent, 100)}%;"
        ></div>
      </div>
    </div>
  {/if}
</div>

<style>
  .section {
    padding: 14px 0;
    border-bottom: 1px solid #222225;
  }

  .section:last-child {
    border-bottom: none;
  }

  .section-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    margin-bottom: 10px;
  }

  .title {
    font-size: 12px;
    font-weight: 600;
    color: #e4e4e7;
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }

  .reset {
    font-family: 'Consolas', 'SF Mono', 'Menlo', monospace;
    font-size: 11px;
    color: #6b6b70;
  }

  .time-row {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 8px;
  }

  .time-pct {
    font-family: 'Consolas', 'SF Mono', 'Menlo', monospace;
    font-size: 11px;
    color: #555;
    min-width: 36px;
    text-align: right;
  }

  .time-track {
    flex: 1;
    height: 3px;
    background-color: #222225;
    overflow: hidden;
  }

  .time-fill {
    height: 100%;
    background-color: #444;
    transition: width 0.4s ease-out;
  }

  @media (prefers-color-scheme: light) {
    .section {
      border-bottom-color: #eee;
    }
    .title {
      color: #1a1a1a;
    }
    .reset {
      color: #999;
    }
    .time-track {
      background-color: #e0e0e0;
    }
    .time-fill {
      background-color: #bbb;
    }
    .time-pct {
      color: #999;
    }
  }
</style>
