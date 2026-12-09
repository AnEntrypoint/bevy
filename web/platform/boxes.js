(function () {
  function applyStyle(el, style) {
    Object.keys(style || {}).forEach(function (k) { el.style[k] = style[k]; });
  }

  function render(node) {
    var el = document.createElement('div');
    el.className = ['box'].concat(node.classes || []).join(' ');
    el.dataset.hovered = 'false';
    applyStyle(el, node.style);
    if (node.viewport) {
      el.style.overflowY = 'auto';
      el.style.height = node.viewport + 'px';
      var inner = document.createElement('div');
      inner.style.height = node.content + 'px';
      inner.style.display = 'flow-root';
      inner.style.overflow = 'hidden';
      el.appendChild(inner);
      (node.children || []).forEach(function (c) { inner.appendChild(render(c)); });
    } else {
      if (node.editing) {
        var input = document.createElement('input');
        input.className = 'text-input';
        input.maxLength = node.maxLength || 40;
        input.value = node.text || '';
        el.appendChild(input);
      } else if (node.text) {
        var span = document.createElement('span');
        span.className = 'text';
        span.textContent = node.text;
        el.appendChild(span);
      }
      (node.children || []).forEach(function (c) { el.appendChild(render(c)); });
    }
    el.addEventListener('pointerenter', function () { el.dataset.hovered = 'true'; });
    el.addEventListener('pointerleave', function () { el.dataset.hovered = 'false'; });
    el.addEventListener('pointerdown', function () { el.classList.add('pressed'); });
    el.addEventListener('pointerup', function () { el.classList.remove('pressed'); });
    el.addEventListener('pointercancel', function () { el.classList.remove('pressed'); });
    if (node.haptic) {
      el.addEventListener('click', function () {
        window.PlatformHaptics.pulse(node.haptic.strength, node.haptic.ms);
      });
    }
    if (node.lock) {
      el.addEventListener('click', function () {
        el.requestPointerLock();
      });
    }
    return el;
  }

  function mount(root, tree) {
    root.innerHTML = '';
    root.appendChild(render(tree));
    if (tree.firstAct) {
      var prompt = document.createElement('div');
      prompt.className = 'first-act';
      prompt.textContent = tree.firstAct;
      root.appendChild(prompt);
      var dismiss = function () {
        prompt.remove();
        window.__firstActDone = true;
        document.removeEventListener('pointerdown', dismiss);
      };
      document.addEventListener('pointerdown', dismiss);
    }
  }

  window.PlatformBoxes = { mount: mount, render: render };
})();
