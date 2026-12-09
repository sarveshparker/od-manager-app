(function () {
  var clock = document.getElementById("clock");
  function tick() {
    if (!clock) return;
    clock.textContent = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  }
  tick();
  setInterval(tick, 15000);

  // Menu overlay.
  var menu = document.getElementById("menu");
  var openBtn = document.getElementById("menu-open");
  function setMenu(open) {
    if (!menu) return;
    menu.hidden = !open;
    if (openBtn) openBtn.setAttribute("aria-expanded", open ? "true" : "false");
    document.body.style.overflow = open ? "hidden" : "";
  }
  if (openBtn) openBtn.addEventListener("click", function () { setMenu(true); });
  var closeBtn = document.getElementById("menu-close");
  if (closeBtn) closeBtn.addEventListener("click", function () { setMenu(false); });
  var dim = document.getElementById("menu-dim");
  if (dim) dim.addEventListener("click", function () { setMenu(false); });
  document.addEventListener("keydown", function (e) { if (e.key === "Escape") setMenu(false); });

  // Underline the current section in the menu.
  var path = location.pathname;
  var best = null;
  document.querySelectorAll("#side-nav a").forEach(function (a) {
    var h = a.getAttribute("href");
    if ((path === h || (h.length > 1 && path.indexOf(h + "/") === 0)) && (!best || h.length > best.getAttribute("href").length)) best = a;
  });
  if (best) best.classList.add("active");
})();
