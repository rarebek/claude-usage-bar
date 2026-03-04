<script lang="ts">
  import type { UsageColor } from '$lib/types';

  interface Props {
    percent: number;
    color: UsageColor;
  }

  let { percent, color }: Props = $props();

  const colorMap = {
    green: '#4ade80',
    orange: '#fb923c',
    red: '#f87171'
  };
</script>

<div class="bar-row">
  <span class="pct" style="color: {colorMap[color]};">{percent}%</span>
  <div class="track">
    <div
      class="fill"
      style="width: {Math.min(percent, 100)}%; background-color: {colorMap[color]};"
    ></div>
  </div>
</div>

<style>
  .bar-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .pct {
    font-family: 'Consolas', 'SF Mono', 'Menlo', monospace;
    font-size: 13px;
    font-weight: 700;
    min-width: 36px;
    text-align: right;
    letter-spacing: -0.5px;
  }

  .track {
    flex: 1;
    height: 6px;
    background-color: #2a2a2e;
    overflow: hidden;
  }

  .fill {
    height: 100%;
    transition: width 0.4s ease-out;
  }

  @media (prefers-color-scheme: light) {
    .track {
      background-color: #e0e0e0;
    }
  }
</style>
