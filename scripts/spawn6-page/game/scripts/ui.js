export function onMount(at, player) { at.dataset.mounted = player.id; }
export function shout(text) { sendAction('buy', { item: text }); }
export default function (ctx, player) {
  if (ctx.world.state.breaks) throw new Error('the screen broke on purpose');
  if (ctx.world.state.empty) return '';
  return `<style>@keyframes pop { from { opacity: 0.2 } to { opacity: 1 } }</style>
  <div id="score" class="fixed top-4 left-4 px-4 py-2 bg-red-500 text-white" style="animation:pop .3s ${ctx.world.state.score}">Score ${ctx.world.state.score}</div>
  <div class="fixed bottom-4 left-1/2"><button id="buy" onclick="shout('hat')">Buy a hat</button><input id="chat" placeholder="say"></div>
  <img id="pic" src="cdn/dot.png" style="position:fixed;left:4px;bottom:4px;width:8px;height:8px">
  <div id="over" data-world-anchor="player/you" data-anchor-offset="0 2 0">over you</div>
  ${ctx.world.state.shop ? '<div data-modal id="shop" class="fixed inset-0 bg-black/50"><p>The shop</p></div>' : ''}`;
}
