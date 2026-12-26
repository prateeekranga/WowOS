<script lang="ts">
  import { headSize, type Day } from '../../lib/dock/today';

  // The tile of the date: our own drawing, a slate head with the weekday and a pale leaf with the day of the month. It is made here and not by the
  // core, so it is the day of the computer's clock, in the language and the digits of `lib/dock/today.ts`, and is drawn again only when the day changes.
  // It takes the icon's rules (size, shadow, magnification) and is as large as the pictures beside it, which the core makes to fill nine tenths of
  // their box (`FILL` in `icons.rs`): the box here is 100 / 0.9 wide.

  let { day }: { day: Day } = $props();
  /** The page can have two tiles (the dock's and a sample's): their gradients must not share a name. */
  const uid = $props.id();
</script>

<svg class="today" viewBox="-5.56 -5.56 111.12 111.12" aria-hidden="true">
  <defs>
    <linearGradient id="{uid}-head" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#4b5568" />
      <stop offset="1" stop-color="#363e4f" />
    </linearGradient>
    <linearGradient id="{uid}-leaf" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#fbfbfd" />
      <stop offset="1" stop-color="#e9ebf0" />
    </linearGradient>
    <clipPath id="{uid}-shape"><rect width="100" height="100" rx="22.5" ry="22.5" /></clipPath>
  </defs>
  <g clip-path="url(#{uid}-shape)">
    <rect width="100" height="100" fill="url(#{uid}-leaf)" />
    <rect width="100" height="31" fill="url(#{uid}-head)" />
    <rect y="31" width="100" height="1.2" fill="#000" opacity="0.14" />
  </g>
  <rect x="0.5" y="0.5" width="99" height="99" rx="22" ry="22" fill="none" stroke="#000" stroke-opacity="0.18" />
  <text class="head" x="50" y="21.5" text-anchor="middle" font-size={headSize(day.weekday) / 10}>{day.weekday}</text>
  <text class="leaf" x="50" y="84" text-anchor="middle">{day.day}</text>
</svg>

<style>
  .today {
    display: block;
    width: 100%;
    height: 100%;
    font-family: var(--font-text);
  }
  .head {
    fill: #fff;
    fill-opacity: 0.94;
    font-weight: 650;
    letter-spacing: 0.04em;
  }
  .leaf {
    fill: #2b3140;
    font-size: 56px;
    font-weight: 400;
    font-variant-numeric: lining-nums tabular-nums;
  }
  /* The picture is the thing, as an icon is: a contrast theme keeps its colours. */
  @media (forced-colors: active) {
    .today {
      forced-color-adjust: none;
    }
  }
</style>
