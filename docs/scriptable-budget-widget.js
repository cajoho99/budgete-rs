// Budget widget for Scriptable (iOS App Store).
//
// 1. Open the app -> Household -> Apple Pay on your phone and create a
//    personal key (it starts with "bgt_").
// 2. Copy this file into a new script in Scriptable.
// 3. Fill in BASE_URL and TOKEN below.
// 4. Add a Scriptable widget to your home screen and choose this script.
//
// The widget only reads data. It uses the same key as the Apple Pay Shortcut
// and can be revoked from the Household page at any time.

const BASE_URL = "https://your-budget.example.com";
const TOKEN = "bgt_replace_with_your_key";

// How many category rows to show. Small widgets fit fewer rows.
const MEDIUM_ROWS = 4;
const SMALL_ROWS = 2;

async function loadSummary() {
  const req = new Request(`${BASE_URL.replace(/\/+$/, "")}/api/widget/summary`);
  req.method = "GET";
  req.headers = { Authorization: `Bearer ${TOKEN}` };
  req.timeoutInterval = 15;
  const data = await req.loadJSON();
  if (!req.response || req.response.statusCode !== 200) {
    throw new Error(data && data.message ? data.message : "Kunde inte hämta budgeten");
  }
  return data;
}

function fmtKr(value) {
  const n = Number(value) || 0;
  const rounded = Math.round(n * 100) / 100;
  const abs = Math.abs(rounded);
  const hasFraction = Math.abs(rounded - Math.round(rounded)) > 0.001;
  const text = abs.toLocaleString("sv-SE", {
    minimumFractionDigits: hasFraction ? 2 : 0,
    maximumFractionDigits: hasFraction ? 2 : 0,
  });
  return (rounded < 0 ? "\u2212" : "") + text + " kr";
}

function shortDate(iso) {
  const date = new Date(`${iso}T12:00:00`);
  return date.toLocaleDateString("sv-SE", { day: "numeric", month: "short" });
}

function colorFromHex(hex) {
  if (typeof hex !== "string" || !/^#[0-9a-fA-F]{6}$/.test(hex)) {
    return Color.gray();
  }
  const r = parseInt(hex.slice(1, 3), 16) / 255;
  const g = parseInt(hex.slice(3, 5), 16) / 255;
  const b = parseInt(hex.slice(5, 7), 16) / 255;
  return new Color(r, g, b, 1);
}

function addCategoryRow(widget, cat) {
  const row = widget.addStack();
  row.layoutHorizontally();
  row.centerAlignContent();
  row.spacing = 5;

  const dot = row.addText("\u25CF");
  dot.font = Font.systemFont(8);
  dot.textColor = colorFromHex(cat.color);

  const name = row.addText(cat.name);
  name.font = Font.systemFont(12);
  name.lineLimit = 1;
  name.textColor = Color.dynamic(new Color("#1f2a22"), new Color("#e8f0e9"));
  name.setContentCompressionResistancePriority(1);

  row.addSpacer();

  const remaining = Number(cat.remaining) || 0;
  const amount = row.addText(fmtKr(remaining));
  amount.font = Font.semiboldMonospacedSystemFont(12);
  amount.textColor =
    remaining < 0
      ? Color.dynamic(new Color("#c0392b"), new Color("#ff8a80"))
      : Color.dynamic(new Color("#2f6f45"), new Color("#8fd6a3"));
  amount.setContentHuggingPriority(2);
}

async function createWidget() {
  const widget = new ListWidget();
  widget.setPadding(14, 16, 14, 16);
  widget.backgroundColor = Color.dynamic(new Color("#f4f7f2"), new Color("#16211b"));
  widget.refreshAfterDate = new Date(Date.now() + 15 * 60 * 1000);

  const textColor = Color.dynamic(new Color("#1f2a22"), new Color("#e8f0e9"));
  const mutedColor = Color.dynamic(new Color("#6b776d"), new Color("#9fb0a3"));

  let data;
  try {
    data = await loadSummary();
  } catch (err) {
    const title = widget.addText("Budget");
    title.font = Font.boldSystemFont(13);
    title.textColor = mutedColor;
    widget.addSpacer(6);
    const message = widget.addText(String(err.message || err));
    message.font = Font.systemFont(12);
    message.textColor = Color.dynamic(new Color("#c0392b"), new Color("#ff8a80"));
    return widget;
  }

  const header = widget.addStack();
  header.layoutHorizontally();
  header.centerAlignContent();

  const label = header.addText("Kvar att spendera");
  label.font = Font.semiboldSystemFont(12);
  label.textColor = mutedColor;

  header.addSpacer();

  const until = header.addText(`t.o.m. ${shortDate(data.period_end)}`);
  until.font = Font.systemFont(10);
  until.textColor = mutedColor;

  widget.addSpacer(4);

  const remaining = Number(data.total_remaining) || 0;
  const amount = widget.addText(fmtKr(remaining));
  amount.font = Font.boldSystemFont(config.widgetFamily === "small" ? 26 : 32);
  amount.lineLimit = 1;
  amount.minimumScaleFactor = 0.6;
  amount.textColor =
    remaining < 0
      ? Color.dynamic(new Color("#c0392b"), new Color("#ff8a80"))
      : textColor;

  const daysLeft = Number(data.days_left) || 0;
  const sub = widget.addText(
    `${fmtKr(data.total_spent)} av ${fmtKr(data.total_budget)} använt · ${daysLeft} dagar kvar`
  );
  sub.font = Font.systemFont(10);
  sub.textColor = mutedColor;
  sub.lineLimit = 1;
  sub.minimumScaleFactor = 0.7;

  const categories = Array.isArray(data.categories) ? data.categories : [];
  const maxRows = config.widgetFamily === "small" ? SMALL_ROWS : MEDIUM_ROWS;
  if (config.widgetFamily !== "small") {
    widget.addSpacer(8);
  }
  if (categories.length === 0) {
    widget.addSpacer();
    const empty = widget.addText("Inga kategorier valda");
    empty.font = Font.systemFont(11);
    empty.textColor = mutedColor;
  } else {
    widget.addSpacer(8);
    for (const cat of categories.slice(0, maxRows)) {
      addCategoryRow(widget, cat);
      widget.addSpacer(3);
    }
    if (categories.length > maxRows) {
      const more = widget.addText(`+${categories.length - maxRows} till`);
      more.font = Font.systemFont(10);
      more.textColor = mutedColor;
    }
  }

  return widget;
}

if (config.runsInWidget) {
  Script.setWidget(await createWidget());
} else {
  const widget = await createWidget();
  if (config.widgetFamily === "small") {
    await widget.presentSmall();
  } else {
    await widget.presentMedium();
  }
}
Script.complete();
