export default function (ctx, tag) { return `<div class="tag" data-hot="${tag.hot}">${tag.name} ${tag.distance}</div>`; }
