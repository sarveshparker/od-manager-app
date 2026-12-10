(function () {
  var reduce = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // Clock in the top bar.
  var clock = document.getElementById("clock");
  function tick() {
    if (clock) clock.textContent = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  }
  tick();
  setInterval(tick, 15000);

  // Underline the current section in the nav.
  var path = location.pathname, best = null;
  document.querySelectorAll("#side-nav a").forEach(function (a) {
    var h = a.getAttribute("href");
    if ((path === h || (h.length > 1 && path.indexOf(h + "/") === 0)) && (!best || h.length > best.getAttribute("href").length)) best = a;
  });
  if (best) best.classList.add("active");

  // Confirm dialogs for forms marked data-confirm (inline handlers are blocked by the CSP).
  document.querySelectorAll("form[data-confirm]").forEach(function (f) {
    f.addEventListener("submit", function (e) { if (!window.confirm(f.getAttribute("data-confirm"))) e.preventDefault(); });
  });

  // Registration: show the class fields only for the class representative role.
  var role = document.getElementById("role"), cr = document.getElementById("cr-fields");
  if (role && cr) {
    var sync = function () { cr.style.display = role.value === "cr" ? "" : "none"; };
    role.addEventListener("change", sync);
    sync();
  }

  // Burst: labels around the square, joined to it by thin radiating lines.
  var stage = document.getElementById("burst");
  if (stage) {
    var NS = "http://www.w3.org/2000/svg";
    var svg = document.createElementNS(NS, "svg");
    stage.insertBefore(svg, stage.firstChild);
    var seed = 7;
    var rnd = function () { seed = (seed * 9301 + 49297) % 233280; return seed / 233280; };
    var extras = [];
    for (var i = 0; i < 26; i++) extras.push({ a: rnd() * 360, len: 0.15 + rnd() * 0.45, o: 0.08 + rnd() * 0.25 });
    var line = function (x1, y1, x2, y2, w, color) {
      var l = document.createElementNS(NS, "line");
      l.setAttribute("x1", x1); l.setAttribute("y1", y1); l.setAttribute("x2", x2); l.setAttribute("y2", y2);
      l.setAttribute("stroke", color); l.setAttribute("stroke-width", w);
      svg.appendChild(l);
    };
    var layout = function () {
      var S = stage.clientWidth, c = S / 2, pad = 0.6 * S;
      svg.setAttribute("viewBox", (-pad) + " " + (-pad) + " " + (2.2 * S) + " " + (2.2 * S));
      while (svg.firstChild) svg.removeChild(svg.firstChild);
      var edge = function (dx, dy) { var t = c / Math.max(Math.abs(dx), Math.abs(dy)); return [c + dx * t, c + dy * t]; };
      extras.forEach(function (e) {
        var r = e.a * Math.PI / 180, dx = Math.cos(r), dy = Math.sin(r), p = edge(dx, dy);
        var outer = p.map(function (v, k) { return v + (k ? dy : dx) * e.len * S; });
        line(p[0], p[1], outer[0], outer[1], 1, "rgba(20,20,22," + e.o + ")");
      });
      stage.querySelectorAll(".bl").forEach(function (el) {
        var a = parseFloat(el.getAttribute("data-a")) * Math.PI / 180;
        var R = c * parseFloat(el.getAttribute("data-r")) * 1.35;
        var dx = Math.cos(a), dy = Math.sin(a);
        var x = c + dx * R, y = c + dy * R;
        el.style.left = x + "px"; el.style.top = y + "px";
        var p = edge(dx, dy), stop = R - 16;
        var major = el.classList.contains("major");
        line(p[0], p[1], c + dx * stop, c + dy * stop, major ? 1.4 : 1, major ? "rgba(20,20,22,.85)" : "rgba(20,20,22,.3)");
      });
    };
    layout();
    window.addEventListener("resize", layout);
  }

  // Sky: a draggable constellation with labelled nodes.
  var canvas = document.getElementById("sky");
  if (canvas) {
    var ctx = canvas.getContext("2d");
    var labels = Array.prototype.slice.call(document.querySelectorAll("#sky-labels span"));
    var s2 = 3;
    var r2 = function () { s2 = (s2 * 16807) % 2147483647; return (s2 - 1) / 2147483646; };
    var pts = [];
    for (var k = 0; k < 170; k++) pts.push({ x: r2() * 1.2 - 0.1, y: r2() * 1.2 - 0.1, z: 0.3 + r2() * 0.7, lab: null });
    labels.forEach(function (el) {
      pts.push({ x: parseFloat(el.getAttribute("data-x")), y: parseFloat(el.getAttribute("data-y")), z: 1, lab: el });
    });
    // join each point to its two nearest neighbours, labelled nodes to four
    var edges = [];
    pts.forEach(function (p, i) {
      var d = pts.map(function (q, j) { return { j: j, d: (p.x - q.x) * (p.x - q.x) + (p.y - q.y) * (p.y - q.y) }; })
        .filter(function (o) { return o.j !== i; }).sort(function (a, b) { return a.d - b.d; });
      var n = p.lab ? 4 : 2;
      for (var m = 0; m < n; m++) edges.push([i, d[m].j]);
    });
    var W = 0, H = 0, dpr = 1, off = { x: 0, y: 0 }, vel = { x: 0, y: 0 }, drag = null, t0 = performance.now();
    var size = function () {
      dpr = window.devicePixelRatio || 1;
      W = canvas.clientWidth; H = canvas.clientHeight;
      canvas.width = W * dpr; canvas.height = H * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    var pos = function (p, t) {
      var drift = reduce ? 0 : Math.sin(t / 4000 + p.x * 9) * 6 * p.z;
      return [p.x * W + off.x * p.z + drift, p.y * H + off.y * p.z + (reduce ? 0 : Math.cos(t / 5000 + p.y * 7) * 5 * p.z)];
    };
    var frame = function (now) {
      var t = now - t0;
      if (!drag) { off.x += vel.x; off.y += vel.y; vel.x *= 0.94; vel.y *= 0.94; }
      ctx.clearRect(0, 0, W, H);
      var P = pts.map(function (p) { return pos(p, t); });
      ctx.lineWidth = 0.6;
      edges.forEach(function (e) {
        var a = pts[e[0]], b = pts[e[1]];
        ctx.strokeStyle = "rgba(255,255,255," + (a.lab || b.lab ? 0.28 : 0.1) + ")";
        ctx.beginPath(); ctx.moveTo(P[e[0]][0], P[e[0]][1]); ctx.lineTo(P[e[1]][0], P[e[1]][1]); ctx.stroke();
      });
      pts.forEach(function (p, i) {
        var r = p.lab ? 2.6 : 0.6 + p.z * 1.1;
        ctx.fillStyle = "rgba(255,255,255," + (p.lab ? 0.95 : 0.25 + p.z * 0.5) + ")";
        ctx.beginPath(); ctx.arc(P[i][0], P[i][1], r, 0, Math.PI * 2); ctx.fill();
        if (p.lab) { p.lab.style.left = P[i][0] + "px"; p.lab.style.top = P[i][1] + "px"; }
      });
      // a thin plumb line down the middle
      ctx.strokeStyle = "rgba(255,255,255,.22)"; ctx.lineWidth = 1;
      ctx.beginPath(); ctx.moveTo(W / 2 + off.x * 0.2, 0); ctx.lineTo(W / 2 + off.x * 0.2, H * 0.72); ctx.stroke();
      requestAnimationFrame(frame);
    };
    canvas.addEventListener("pointerdown", function (e) { drag = { x: e.clientX, y: e.clientY }; canvas.setPointerCapture(e.pointerId); });
    canvas.addEventListener("pointermove", function (e) {
      if (!drag) return;
      vel.x = e.clientX - drag.x; vel.y = e.clientY - drag.y;
      off.x += vel.x; off.y += vel.y; drag = { x: e.clientX, y: e.clientY };
    });
    var end = function () { drag = null; };
    canvas.addEventListener("pointerup", end);
    canvas.addEventListener("pointercancel", end);
    size();
    window.addEventListener("resize", size);
    requestAnimationFrame(frame);
  }
})();
