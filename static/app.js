(function () {
  // Local clock in the top bar.
  var clock = document.getElementById("clock");
  function tick() {
    if (!clock) return;
    var d = new Date();
    var t = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
    var tz = (Intl.DateTimeFormat([], { timeZoneName: "short" }).formatToParts(d).find(function (p) { return p.type === "timeZoneName"; }) || {}).value || "";
    clock.textContent = t + " " + tz;
  }
  tick();
  setInterval(tick, 15000);

  // Mobile menu toggle.
  var toggle = document.getElementById("menu-toggle");
  var nav = document.getElementById("side-nav");
  if (toggle && nav) toggle.addEventListener("click", function () { nav.classList.toggle("open"); });

  // Highlight the current section in the sidebar.
  var path = location.pathname;
  var best = null;
  document.querySelectorAll("#side-nav a").forEach(function (a) {
    var h = a.getAttribute("href");
    if ((path === h || (h.length > 1 && path.indexOf(h + "/") === 0)) && (!best || h.length > best.getAttribute("href").length)) best = a;
  });
  if (best) best.classList.add("active");
})();
