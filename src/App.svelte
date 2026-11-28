<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onDestroy } from 'svelte';

  type Link = 'idle' | 'connecting' | 'connected';
  type Settings = { transparency: number; color: string };
  const BARS = [0.55, 0.8, 1, 0.8, 0.55];

  let link = $state<Link>('idle');
  let level = $state(0);
  let shake = $state(false);

  // 托盘菜单改的设置只改 CSS 变量，不用重排组件
  function apply(s: Settings) {
    const root = document.documentElement;
    root.dataset.color = s.color;
    root.style.setProperty('--alpha', String((100 - s.transparency) / 100));
  }

  invoke<Link>('link').then((l) => (link = l));
  invoke<Settings>('settings').then(apply);
  const offs = Promise.all([
    listen<Link>('link', (e) => (link = e.payload)),
    listen<number>('level', (e) => (level = e.payload)),
    listen<Settings>('settings', (e) => apply(e.payload)),
    listen('fail', () => {
      shake = true;
      setTimeout(() => (shake = false), 500);
    }),
  ]);
  onDestroy(() => offs.then((fs) => fs.forEach((f) => f())));

  // 峰值是线性振幅，开方后小音量也看得见
  const h = (k: number) => Math.min(1, Math.sqrt(level) * k * 1.25);

  function drag(e: MouseEvent) {
    if (e.button === 0 && !(e.target as HTMLElement).closest('button')) {
      getCurrentWindow().startDragging();
    }
  }
</script>

<!-- 整个窗口可拖动，按钮除外 -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<main class="glass" onmousedown={drag}>
  <div class="meter" class:live={link === 'connected'}>
    {#each BARS as k}
      <span style:--h={h(k)}></span>
    {/each}
  </div>
  <button
    class="power {link}"
    class:shake
    aria-label={link === 'idle' ? '连接手机' : '断开手机'}
    onclick={() => invoke('toggle')}
  >
    <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
      <path d="M12 3v8" />
      <path d="M7.05 6.5a7 7 0 1 0 9.9 0" />
    </svg>
  </button>
</main>

<style>
  main {
    height: 100%;
    box-sizing: border-box;
    border-radius: 32px;
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 18px 0 10px;
    gap: 12px;
  }
  .meter {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 4px;
    position: relative;
  }
  .meter span {
    width: 5px;
    height: calc(8px + (100% - 8px) * var(--h));
    border-radius: 3px;
    background: var(--text-dim);
    opacity: 0.45;
    transition: height 90ms linear, background 300ms, opacity 300ms;
  }
  .meter.live span {
    background: linear-gradient(180deg, rgb(var(--accent-a)), rgb(var(--accent-b)));
    opacity: 1;
    box-shadow: 0 0 6px rgb(var(--accent-a) / 0.5);
  }
  .power {
    position: relative;
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: 50%;
    border: 1px solid var(--glass-stroke);
    /* 跟文字色取，浅色主题下按钮底不会变成看不清的白 */
    background: color-mix(in srgb, var(--text) 10%, transparent);
    box-shadow: inset 0 1px 0 var(--glass-highlight);
    color: var(--text-dim);
    display: grid;
    place-items: center;
    cursor: pointer;
    padding: 0;
    transition: background 250ms, color 250ms, transform 120ms;
  }
  .power:hover {
    background: color-mix(in srgb, var(--text) 18%, transparent);
  }
  .power:active {
    transform: scale(0.92);
  }
  .power svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    /* 浅色桌面上透明窗口里也能看清图标 */
    filter: drop-shadow(0 1px 2px rgb(0 0 0 / 0.3));
  }
  .power.connecting {
    color: rgb(var(--accent-a));
    animation: breathe 1.4s ease-in-out infinite;
  }
  .power.connected {
    color: #fff;
    background: linear-gradient(180deg, rgb(var(--accent-a)), rgb(var(--accent-b)));
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.45), 0 0 16px rgb(var(--accent-a) / 0.5);
  }
  .power.shake {
    animation: shake 0.45s;
  }
  @keyframes breathe {
    50% {
      box-shadow: inset 0 1px 0 var(--glass-highlight), 0 0 14px rgb(var(--accent-a) / 0.55);
    }
  }
  @keyframes shake {
    25% { transform: translateX(-3px); }
    75% { transform: translateX(3px); }
  }
</style>
