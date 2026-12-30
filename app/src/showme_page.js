// Rookery — what the person does on a page, while they teach an agent.
//
// Runs inside each page of that agent's own browser, only while Rookery is
// recording. It reports meaning, never pixels or keystrokes: what was
// clicked (its role and visible name), what was typed once a field is left,
// what was chosen, which files were picked (names only). A password,
// one-time code, card number or any saved-login field is never read: it is
// reported as "sign in here" with its label only.
(() => {
  if (window.__rookeryRecording) return;
  window.__rookeryRecording = true;
  // Taken now, before the page's own code runs: a page can't read the
  // token, so it can't forge a step by calling the binding itself.
  const bind = window.__rookeryStep;
  const TOKEN = "__TOKEN__";
  const send = (e) => {
    try {
      if (typeof bind === "function") bind(Object.assign({}, e, { rk: TOKEN }));
    } catch (_) {}
  };
  const clean = (t) => String(t || "").replace(/\s+/g, " ").trim().slice(0, 120);
  const SECRET = /pass|pwd|otp|one.?time|2fa|mfa|totp|verif.*code|security.?code|\bpin\b|cvv|cvc|csc|card.?(num|no)|cc.?num|iban|\bssn\b|social.?security|secret|token|api.?key/i;
  const BUTTONS = /^(submit|button|reset|image)$/;
  const roleOf = (el) => {
    const r = el.getAttribute("role");
    if (r) return r;
    switch (el.tagName) {
      case "A": return "link";
      case "BUTTON": case "SUMMARY": return "button";
      case "SELECT": return "list";
      case "TEXTAREA": return "text box";
      case "INPUT":
        if (el.type === "checkbox") return "checkbox";
        if (el.type === "radio") return "option";
        if (el.type === "file") return "file picker";
        if (BUTTONS.test(el.type)) return "button";
        return "text box";
    }
    return el.isContentEditable ? "text box" : "";
  };
  const nameOf = (el) => {
    let n = el.getAttribute("aria-label") || "";
    const by = el.getAttribute("aria-labelledby");
    if (!n && by) n = by.split(/\s+/).map((id) => (document.getElementById(id) || {}).textContent || "").join(" ");
    if (!n && el.labels && el.labels.length) {
      // the label's own words, without the field's value inside it
      const l = el.labels[0].cloneNode(true);
      l.querySelectorAll("input,select,textarea").forEach((x) => x.remove());
      n = l.textContent;
    }
    if (!n && el.tagName === "INPUT" && BUTTONS.test(el.type)) n = el.value;
    if (!n && !/^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName)) n = el.innerText || el.textContent;
    if (!n) n = el.getAttribute("placeholder") || el.getAttribute("title") || el.getAttribute("alt") || el.getAttribute("name") || "";
    if (!n && el.querySelector) {
      const img = el.querySelector("img[alt]");
      if (img) n = img.alt;
    }
    return clean(n);
  };
  const secretField = (el) => {
    if (el.type === "password") return true;
    const ac = (el.getAttribute("autocomplete") || "").toLowerCase();
    if (/password|one-time-code|cc-|webauthn|transaction/.test(ac)) return true;
    const label = el.labels && el.labels[0] ? el.labels[0].textContent : "";
    const hint = [el.name, el.id, el.getAttribute("aria-label"), el.getAttribute("placeholder"), label].join(" ");
    return SECRET.test(hint);
  };
  const ACTIVE = "a,button,input,select,textarea,summary,label,option,[role],[onclick],[tabindex]";
  document.addEventListener("click", (ev) => {
    if (!ev.isTrusted) return;
    const path = ev.composedPath ? ev.composedPath() : [ev.target];
    const el = path.find((x) => x && x.matches && x.matches(ACTIVE)) || ev.target;
    if (!el || !el.tagName) return;
    // putting the cursor in a field isn't a step: what's typed there is
    if (/^(TEXTAREA|SELECT|OPTION)$/.test(el.tagName) || el.isContentEditable) return;
    if (el.tagName === "INPUT" && !BUTTONS.test(el.type) && el.type !== "checkbox" && el.type !== "radio") return;
    // a label clicks its field, which reports itself
    if (el.tagName === "LABEL" && el.control) return;
    const e = { k: "click", role: roleOf(el), name: nameOf(el) };
    if (el.tagName === "INPUT" && (el.type === "checkbox" || el.type === "radio")) e.on = !!el.checked;
    send(e);
  }, true);
  document.addEventListener("change", (ev) => {
    const el = ev.target;
    if (!el || !el.tagName) return;
    // a list chosen from reports itself whoever set it (some pages set lists
    // from script); every other change must come from the person
    if (!ev.isTrusted && el.tagName !== "SELECT") return;
    if (el.tagName === "SELECT") {
      send({ k: "choose", role: "list", name: nameOf(el), value: clean(Array.from(el.selectedOptions).map((o) => o.text).join(", ")) });
      return;
    }
    if (el.tagName === "INPUT" && el.type === "file") {
      send({ k: "upload", role: "file picker", name: nameOf(el), files: Array.from(el.files || []).map((f) => clean(f.name)) });
      return;
    }
    if (el.tagName === "INPUT" && (BUTTONS.test(el.type) || el.type === "checkbox" || el.type === "radio")) return;
    if (el.tagName === "INPUT" || el.tagName === "TEXTAREA") {
      // the field's own name too, so its value is masked in addresses
      if (secretField(el)) send({ k: "signin", role: roleOf(el), name: nameOf(el), field: clean(el.name || el.id) });
      else send({ k: "type", role: roleOf(el), name: nameOf(el), value: String(el.value || "").slice(0, 500) });
    }
  }, true);
  document.addEventListener("focusout", (ev) => {
    const el = ev.target;
    if (!ev.isTrusted || !el || !el.isContentEditable) return;
    send({ k: "type", role: "text box", name: nameOf(el), value: String(el.innerText || "").slice(0, 500) });
  }, true);
  document.addEventListener("submit", (ev) => {
    if (!ev.isTrusted) return;
    const f = ev.target;
    send({ k: "submit", name: clean(f.getAttribute("aria-label") || f.getAttribute("name") || "") });
  }, true);
})();
