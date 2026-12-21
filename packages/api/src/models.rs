use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Core domain types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Category {
    pub id: Uuid,
    pub name: String,
    pub color: String,
    /// `None` for top-level categories; `Some(parent_id)` for subcategories.
    pub parent_id: Option<Uuid>,
    /// When `true`, transactions in this category are excluded from dashboard
    /// totals and analytics aggregations.
    pub ignored: bool,
}

impl Category {
    /// Returns `true` when this category's transactions should be excluded from
    /// totals and analytics aggregations.
    pub fn is_ignored(&self) -> bool {
        self.ignored
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Group {
    pub id: Uuid,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Transaction {
    pub id: Uuid,
    pub date: Option<NaiveDate>,
    pub description: String,
    /// Negative = expense, positive = income. SEK.
    pub amount: Decimal,
    pub source: String,
    pub currency: String,
    pub is_pending: bool,
    /// `None` when the transaction has not yet been classified.
    pub category: Option<Category>,
    /// Set when this row is a part split off another purchase.
    #[serde(default)]
    pub split_of: Option<Uuid>,
    /// The household member who paid (whose card or account); `None` = unknown.
    #[serde(default)]
    pub paid_by: Option<Uuid>,
    /// Display name of `paid_by`.
    #[serde(default)]
    pub paid_by_name: Option<String>,
    /// Who the purchase was for: `None` = shared by the household, otherwise
    /// the member (e.g. one person's hobby). Independent of who paid.
    #[serde(default)]
    pub for_user: Option<Uuid>,
    /// Display name of `for_user`.
    #[serde(default)]
    pub for_user_name: Option<String>,
    /// A matched transfer or outlay repayment excluded from spending reports.
    #[serde(default)]
    pub is_linked: bool,
}

impl Transaction {
    /// Whether this transaction should be excluded from spending and income totals.
    pub fn is_ignored(&self) -> bool {
        self.is_linked || self.category.as_ref().is_some_and(|c| c.is_ignored())
    }
}

// ---------------------------------------------------------------------------
// Server function I/O types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ImportResult {
    pub imported: u32,
    pub skipped: u32,
    pub pending: u32,
    /// Live (Apple Pay) purchases confirmed by a row in this file.
    #[serde(default)]
    pub confirmed: u32,
    /// Live purchases older than a week still not found in any bank file.
    #[serde(default)]
    pub unconfirmed: u32,
    /// New purchases sorted straight away by one of the household's rules.
    #[serde(default)]
    pub auto_categorized: u32,
}

/// "Always sort purchases whose description contains `pattern` as `category`."
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CategoryRule {
    pub id: Uuid,
    pub pattern: String,
    pub category: Category,
    #[serde(default)]
    pub for_user: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct TransactionFilter {
    pub unprocessed_only: bool,
    pub category_id: Option<Uuid>,
    pub group_id: Option<Uuid>,
    pub date_from: Option<NaiveDate>,
    pub date_to: Option<NaiveDate>,
    /// When `true`, transactions belonging to ignored categories are excluded.
    pub exclude_ignored: bool,
}

/// Request to update the mutable fields of an existing transaction.
/// All fields are optional — only `Some` values are applied.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UpdateTransactionRequest {
    pub id: Uuid,
    pub date: Option<NaiveDate>,
    pub description: Option<String>,
    pub amount: Option<Decimal>,
    pub currency: Option<String>,
    pub source: Option<String>,
    /// Change who paid and who it was for (`None` = leave as is).
    #[serde(default)]
    pub payer: Option<PayerUpdate>,
}

/// Who paid for a purchase, and who it was for (`None` = shared).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PayerUpdate {
    pub paid_by: Option<Uuid>,
    pub for_user: Option<Uuid>,
}

/// Request to create one transaction manually from the upload page.
/// No `category_id` is provided — these transactions enter the unprocessed
/// queue so they can be classified the same way as CSV imports (bulk-added
/// ones are sorted by the household's rules first, like CSV imports).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CreateTransactionRequest {
    pub date: Option<NaiveDate>,
    pub description: String,
    pub amount: Decimal,
    pub currency: String,
    pub source: String,
    /// Who paid; `None` = whoever enters it.
    #[serde(default)]
    pub paid_by: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DashboardStats {
    /// Total expenses this calendar month (negative value → stored as positive for display)
    pub month_expenses: Decimal,
    /// Total income this calendar month
    pub month_income: Decimal,
    /// Number of transactions with category_id IS NULL
    pub unprocessed_count: i64,
    /// All categories with spend this month, with parent hierarchy info for client-side grouping.
    pub top_categories: Vec<CategorySpend>,
    /// Month-over-month expense delta percentage
    pub mom_delta_pct: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CategorySpend {
    pub category_id: Uuid,
    pub category_name: String,
    pub category_color: String,
    /// `Some` when this entry is a subcategory; the parent's id.
    pub parent_id: Option<Uuid>,
    /// Display name of the parent category, when `parent_id` is set.
    pub parent_name: Option<String>,
    /// Color of the parent category, when `parent_id` is set.
    pub parent_color: Option<String>,
    /// Total expense in this category over the range, as a positive value.
    /// A category can hold both expenses and income (e.g. a purchase and a
    /// later reimbursement), so these are tracked separately rather than netted.
    pub expenses: Decimal,
    /// Total income in this category over the range, as a positive value.
    pub income: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpendingOverTime {
    pub period_start: NaiveDate,
    pub expenses: Decimal,
    pub income: Decimal,
}

/// State returned by the classify queue endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueueState {
    /// The oldest unclassified, non-pending transaction; `None` when the queue is empty.
    pub next: Option<Transaction>,
    /// The next few transactions after `next` (read-only preview, up to 3).
    pub upcoming: Vec<Transaction>,
    /// Total number of unclassified, non-pending transactions (including `next`).
    pub remaining: i64,
    /// The category most often assigned to previously classified transactions
    /// with the same description as `next`; `None` when no history exists.
    pub suggested_category: Option<Category>,
    /// `true` when `suggested_category` comes from one of the household's
    /// rules rather than from earlier purchases.
    #[serde(default)]
    pub suggestion_from_rule: bool,
    /// Recipient of the suggested rule, with None meaning shared.
    #[serde(default)]
    pub suggested_for_user: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HouseholdMember {
    #[serde(default)]
    pub id: Uuid,
    pub name: Option<String>,
    pub email: Option<String>,
    /// Whether this member is the signed-in user.
    #[serde(default)]
    pub is_me: bool,
}

impl HouseholdMember {
    /// A short, friendly name: the first name, else the part of the e-mail
    /// before "@", else "?".
    pub fn short_name(&self) -> String {
        self.name
            .as_deref()
            .and_then(|n| n.split_whitespace().next())
            .map(str::to_string)
            .or_else(|| {
                self.email
                    .as_deref()
                    .and_then(|e| e.split('@').next())
                    .map(str::to_string)
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "?".to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HouseholdInfo {
    pub id: Uuid,
    pub name: String,
    pub invite_code: String,
    pub members: Vec<HouseholdMember>,
}

/// All supported transaction import sources.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ImportSource {
    Amex,
    Nordea,
    /// ICA Bank CSV export (`Datum;Text;Typ;Belopp;Saldo`).
    Ica,
    /// Swedbank CSV export (Windows-1252 encoded, base64-encoded for transport).
    Swedbank,
}

impl std::fmt::Display for ImportSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportSource::Amex => write!(f, "amex"),
            ImportSource::Nordea => write!(f, "nordea"),
            ImportSource::Ica => write!(f, "ica"),
            ImportSource::Swedbank => write!(f, "swedbank"),
        }
    }
}

// ---------------------------------------------------------------------------
// Budget / salary period
// ---------------------------------------------------------------------------

/// The unit a budget period's length is counted in.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum PeriodUnit {
    Day,
    Month,
}

/// A household's configurable budget / salary period: a recurring window used to
/// frame analytics (e.g. the 25th of each month to the day before the next 25th).
///
/// `anchor` is a reference start date. For `Month` units its day-of-month is the
/// start day and its month sets the phase for multi-month cycles; for `Day` units
/// it is the tiling origin. `respect_red_days` only affects `Month` cycles.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BudgetPeriodConfig {
    pub unit: PeriodUnit,
    pub count: i32,
    pub anchor: NaiveDate,
    pub respect_red_days: bool,
}

// ---------------------------------------------------------------------------
// Budgets
// ---------------------------------------------------------------------------

/// The section of the budget a top-level category belongs to, like the
/// blocks of a household budget sheet.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BudgetKind {
    /// Money coming in (salary, benefits).
    Income,
    /// The same every month (rent, insurance, subscriptions).
    Fixed,
    /// Changes from month to month (food, fun, clothes).
    Variable,
    /// Money put aside (savings account, funds, pension).
    Savings,
}

impl BudgetKind {
    pub const ALL: [BudgetKind; 4] = [
        BudgetKind::Income,
        BudgetKind::Fixed,
        BudgetKind::Variable,
        BudgetKind::Savings,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            BudgetKind::Income => "income",
            BudgetKind::Fixed => "fixed",
            BudgetKind::Variable => "variable",
            BudgetKind::Savings => "savings",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        BudgetKind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// Whether this section is money going out to be spent (fixed or variable).
    pub fn is_spending(self) -> bool {
        matches!(self, BudgetKind::Fixed | BudgetKind::Variable)
    }
}

/// One top-level category's line in the budget for the current period.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Envelope {
    pub category_id: Uuid,
    pub name: String,
    pub color: String,
    /// The budget section; inferred from history when not chosen yet.
    pub kind: BudgetKind,
    /// Whether `kind` was chosen by the household (false = inferred).
    pub kind_chosen: bool,
    /// The budget for this period, scaled from the stored monthly amount.
    pub budget: Option<Decimal>,
    /// The stored monthly budget before scaling to this budget period. For a
    /// parent category this includes budgets set on its subcategories.
    #[serde(default)]
    pub monthly_budget: Option<Decimal>,
    /// The monthly amount stored directly on this parent category, before
    /// adding subcategory budgets (used when editing).
    #[serde(default)]
    pub own_monthly_budget: Option<Decimal>,
    /// The actual outcome this period ("utfall"), never negative: money
    /// received for income, net money out (purchases minus refunds) otherwise.
    pub spent: Decimal,
    /// A suggested budget: the average outcome over recent periods, rounded up.
    pub suggested: Decimal,
    /// Whether what is left (or overspent) carries into the next period.
    #[serde(default)]
    pub rollover: bool,
    /// Money carried in from earlier periods: positive = saved up,
    /// negative = overspent. Zero unless `rollover` is on.
    #[serde(default)]
    pub carried: Decimal,
    /// Subcategories of this top-level category with their actual outcome.
    #[serde(default)]
    pub subcategories: Vec<SubcategoryEnvelope>,
}

impl Envelope {
    /// What can be spent this period: the budget plus anything carried in.
    pub fn available(&self) -> Decimal {
        self.budget.unwrap_or_default() + self.carried
    }
}

/// One subcategory's line nested under its top-level budget category.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SubcategoryEnvelope {
    pub category_id: Uuid,
    pub name: String,
    pub color: String,
    /// The actual outcome this period, same convention as [`Envelope::spent`].
    pub spent: Decimal,
    /// The budget set on this subcategory for the period, scaled from monthly.
    #[serde(default)]
    pub budget: Option<Decimal>,
    /// The stored monthly budget before scaling to this budget period.
    #[serde(default)]
    pub monthly_budget: Option<Decimal>,
    /// A suggested monthly budget from recent history.
    #[serde(default)]
    pub suggested: Decimal,
}

/// Everything the Budget page needs for the current period.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BudgetOverview {
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    /// Today's date on the server, so the client never disagrees on "days left".
    pub today: NaiveDate,
    /// Top-level spending categories, budgeted ones first.
    pub envelopes: Vec<Envelope>,
    /// Money that came in this period.
    pub income: Decimal,
    /// Purchases this period that have no category yet.
    pub unsorted_count: i64,
    pub unsorted_spent: Decimal,
    /// Balance of Utlägg: negative = friends still owe you this much.
    #[serde(default)]
    pub outlay_balance: Decimal,
    /// Patterns, repeated spending and the purchase calendar for the home page.
    pub insights: SpendingInsights,
    /// Categories picked for the overview's "left to spend" strip. `None`
    /// means the household has not configured it yet (use defaults).
    #[serde(default)]
    pub overview_category_ids: Option<Vec<Uuid>>,
}

// ---------------------------------------------------------------------------
// Spending insights (home page)
// ---------------------------------------------------------------------------

/// Spending patterns for the current budget period plus repeated spending
/// across recent budget periods. All spending amounts are positive.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpendingInsights {
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub total_spent: Decimal,
    pub purchase_count: i64,
    /// Spending categories, largest first. `category_id == None` is unsorted.
    pub categories: Vec<CategoryInsight>,
    /// Places/descriptions where the most money went this period.
    pub common_spends: Vec<MerchantSpend>,
    /// Places/descriptions bought more than once across recent budget periods.
    pub repeated_spends: Vec<RepeatedSpend>,
    /// Purchases grouped by day for the calendar view, oldest day first.
    pub calendar: Vec<DaySpending>,
    /// Start of the window used to find repeated spending.
    pub lookback_start: NaiveDate,
    /// Number of budget periods in the repeated-spending window (current one included).
    pub lookback_periods: i32,
}

/// One top-level category's spending this period, with subcategory breakdown.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CategoryInsight {
    /// `None` for purchases that have not been sorted yet.
    pub category_id: Option<Uuid>,
    /// Empty for unsorted purchases; the UI shows a translated label.
    pub name: String,
    pub color: String,
    pub spent: Decimal,
    pub purchases: i64,
    /// Spending in the previous budget period, for a simple comparison.
    pub previous_spent: Decimal,
    pub subcategories: Vec<SubcategoryInsight>,
}

/// One subcategory's spending inside its parent category.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SubcategoryInsight {
    pub category_id: Uuid,
    pub name: String,
    pub color: String,
    pub spent: Decimal,
    pub purchases: i64,
}

/// One place (normalised purchase description) that took money this period.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MerchantSpend {
    pub name: String,
    pub category_id: Option<Uuid>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
    /// Total spent at this place, positive.
    pub total: Decimal,
    pub purchases: i64,
    /// Average per purchase, positive.
    pub average: Decimal,
    pub last_date: NaiveDate,
}

/// One place/description that repeats across recent budget periods.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RepeatedSpend {
    pub name: String,
    pub category_id: Option<Uuid>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
    pub total: Decimal,
    pub purchases: i64,
    pub average: Decimal,
    /// Average spent per budget period over the lookback window.
    pub per_period: Decimal,
    pub first_date: NaiveDate,
    pub last_date: NaiveDate,
}

/// One day's purchases for the calendar view.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DaySpending {
    pub date: NaiveDate,
    pub total: Decimal,
    pub purchases: Vec<DayPurchase>,
}

/// A single purchase in the calendar day list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DayPurchase {
    pub description: String,
    /// Positive expense amount.
    pub amount: Decimal,
    pub category_id: Option<Uuid>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
}

/// Purchases in one category grouped by repeated description, largest group
/// first (used by the expandable budget sheet).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CategoryPurchaseGroup {
    pub name: String,
    pub total: Decimal,
    pub purchases: i64,
    pub average: Decimal,
    /// Individual purchases in this group, largest first.
    pub items: Vec<CategoryPurchaseItem>,
}

/// One purchase inside a [`CategoryPurchaseGroup`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CategoryPurchaseItem {
    pub date: NaiveDate,
    pub description: String,
    /// Positive expense amount.
    pub amount: Decimal,
    /// Who paid, when known.
    #[serde(default)]
    pub paid_by_name: Option<String>,
    /// Who the purchase was for; `None` means shared by the household.
    #[serde(default)]
    pub for_user_name: Option<String>,
}

// ---------------------------------------------------------------------------
// No-spend streak goals
// ---------------------------------------------------------------------------

/// A habit goal such as "7 days without buying food out". Counts consecutive
/// days with no expense in the chosen category (or any category when `category`
/// is `None`) from `start_date` through today.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpendingStreak {
    pub id: Uuid,
    /// `None` means any spending counts as breaking the streak.
    pub category: Option<Category>,
    pub target_days: i32,
    pub start_date: NaiveDate,
    /// Consecutive no-spend days ending today.
    pub current_days: i32,
    /// Longest no-spend run since `start_date`.
    pub best_days: i32,
    pub last_spend_date: Option<NaiveDate>,
}

// ---------------------------------------------------------------------------
// Upcoming payments
// ---------------------------------------------------------------------------

/// A manually planned upcoming payment. Recurring charges predicted from
/// history are combined with these on the home page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlannedPayment {
    pub id: Uuid,
    pub description: String,
    /// Expected money out, as a positive value.
    pub amount: Decimal,
    pub due_date: NaiveDate,
    pub category: Option<Category>,
}

// ---------------------------------------------------------------------------
// Weekly checkup (guided ritual)
// ---------------------------------------------------------------------------

/// Everything the guided weekly checkup needs for the last seven days.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WeeklyCheckup {
    pub week_start: NaiveDate,
    pub week_end: NaiveDate,
    pub spent: Decimal,
    pub previous_spent: Decimal,
    pub income: Decimal,
    pub previous_income: Decimal,
    pub purchases: i64,
    pub previous_purchases: i64,
    /// Spending by top-level category during the week, largest first.
    pub top_categories: Vec<CheckupCategory>,
    /// Spending per payer during the week.
    pub by_payer: Vec<CheckupPayer>,
    pub unsorted_count: i64,
    pub unsorted_spent: Decimal,
    /// A few recent unsorted purchases to sort.
    pub recent_unsorted: Vec<CheckupTransaction>,
    /// Upcoming recurring/manual payments in the next two weeks.
    pub upcoming: Vec<CheckupUpcoming>,
    pub goals: Vec<SavingsGoal>,
    pub streaks: Vec<SpendingStreak>,
    pub last_completed_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Optional shared intention from the most recent completed checkup.
    pub last_note: Option<String>,
    pub completed_this_week: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CheckupCategory {
    pub category_id: Option<Uuid>,
    pub name: String,
    pub color: String,
    pub spent: Decimal,
    pub purchases: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CheckupPayer {
    pub name: Option<String>,
    pub spent: Decimal,
    pub purchases: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CheckupTransaction {
    pub id: Uuid,
    pub date: Option<NaiveDate>,
    pub description: String,
    /// Signed transaction amount (negative = expense).
    pub amount: Decimal,
    pub paid_by_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CheckupUpcoming {
    pub name: String,
    pub amount: Decimal,
    pub date: NaiveDate,
    pub from_history: bool,
    pub cadence: Option<Cadence>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
}

/// A budget amount and section to store for one top-level category
/// (an amount of zero clears the budget but keeps the section).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BudgetAmount {
    pub category_id: Uuid,
    pub amount: Decimal,
    pub kind: BudgetKind,
    /// Carry what is left (or overspent) into the next period. Only spending
    /// sections (fixed, variable) can roll over.
    #[serde(default)]
    pub rollover: bool,
}

// ---------------------------------------------------------------------------
// Live Apple Pay purchases
// ---------------------------------------------------------------------------

/// A personal token for the Wallet Shortcut (the secret itself is never sent back).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WalletToken {
    pub id: Uuid,
    pub paid_by: Uuid,
    pub name: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
}

// ---------------------------------------------------------------------------
// Splitting purchases
// ---------------------------------------------------------------------------

/// One part to split off a purchase: how much (in kronor, positive) goes to
/// which category. What is not split off stays on the original purchase.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SplitPart {
    pub category_id: Uuid,
    pub amount: Decimal,
}

/// Net spending in one top-level category for one "for whom" (per-person view).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PersonSpend {
    pub category_id: Uuid,
    pub category_name: String,
    pub category_color: String,
    /// `None` = shared by the household.
    pub for_user: Option<Uuid>,
    /// Net money out (purchases minus refunds).
    pub spent: Decimal,
}

// ---------------------------------------------------------------------------
// Recurring charges (subscriptions)
// ---------------------------------------------------------------------------

/// How often a recurring charge comes back.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Cadence {
    Weekly,
    Monthly,
    Quarterly,
    Yearly,
}

/// A charge that comes back at a steady pace for about the same amount,
/// detected from the household's purchases (nothing is stored).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecurringCharge {
    /// The description of the latest charge.
    pub name: String,
    /// The category of the latest charge, if it is sorted.
    pub category: Option<Category>,
    pub cadence: Cadence,
    /// The usual (median) amount, as a positive value.
    pub typical_amount: Decimal,
    /// The latest amount, as a positive value.
    pub last_amount: Decimal,
    pub last_date: NaiveDate,
    pub next_expected: NaiveDate,
    /// What it costs per month at the latest price (the usual amount when
    /// the latest charge is an outlier), as a positive value.
    pub monthly_cost: Decimal,
    pub occurrences: u32,
    /// Latest amount minus the one before, when they differ by more than 1 %.
    pub price_change: Option<Decimal>,
    /// `false` when it is well past the next expected date (possibly stopped).
    pub active: bool,
}

// ---------------------------------------------------------------------------
// Savings goals
// ---------------------------------------------------------------------------

/// Something the household is saving up for, with progress taken from the
/// transactions in the linked category or project.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavingsGoal {
    pub id: Uuid,
    pub name: String,
    /// What to reach, as a positive value.
    pub target_amount: Decimal,
    pub target_date: Option<NaiveDate>,
    /// Money is counted from this date onward.
    pub start_date: NaiveDate,
    /// Money sorted into this category (or its subcategories) counts.
    pub category: Option<Category>,
    /// Money tagged with this project counts.
    pub group: Option<Group>,
    /// Put aside so far (money out minus money taken back), may be negative.
    pub saved: Decimal,
}

/// A savings goal to create or update. At most one of `category_id` and
/// `group_id` may be set.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GoalInput {
    pub name: String,
    pub target_amount: Decimal,
    pub target_date: Option<NaiveDate>,
    pub category_id: Option<Uuid>,
    pub group_id: Option<Uuid>,
    /// Count money from this date; today when `None` on create, unchanged on update.
    pub start_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransactionLink {
    pub incoming_id: Uuid,
    pub outgoing_id: Uuid,
    pub is_transfer: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransactionLinks {
    pub links: Vec<TransactionLink>,
    pub outlay_categories: Vec<Uuid>,
}
