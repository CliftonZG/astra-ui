//! Banking navigation flow example exercising [`NavStack`] direct back-stack manipulation
//! and [`nav_host_settled`] unique keyed lifetimes.
//!
//! Demonstrates:
//! - Auth flow (`Login` -> `Otp` -> `Dashboard`) wiping auth history via `reset()`.
//! - Transfer wizard (`Transfer` -> `Review` -> `Confirm` -> `Receipt`) collapsing
//!   intermediate steps atomically via `pop_up_to_and_push()` so Back returns to `Dashboard`.
//!
//! Run with:
//! `cargo run -p astra-app --example banking_nav`

use astra::prelude::*;
use astra::runtime::nav_stack::NavStack;
use astra::ui_widgets::nav_host::nav_host_settled;
use astra_app::{run_app, AppConfig};

#[derive(Debug, Clone, PartialEq, Eq)]
enum BankRoute {
    Login,
    Otp,
    Dashboard,
    Transfer,
    Review,
    Confirm,
    Receipt(u32),
}

impl BankRoute {
    fn label(&self) -> String {
        match self {
            Self::Login => "Login".into(),
            Self::Otp => "OTP".into(),
            Self::Dashboard => "Dashboard".into(),
            Self::Transfer => "Transfer".into(),
            Self::Review => "Review".into(),
            Self::Confirm => "Confirm".into(),
            Self::Receipt(id) => format!("Receipt #{id}"),
        }
    }
}

fn main() {
    let nav = signal(NavStack::new(BankRoute::Login));

    let cfg = AppConfig::default()
        .title("Astra UI — Banking NavStack")
        .size(560.0, 320.0);

    run_app(cfg, move || {
        nav.with(move |stack| {
        let breadcrumb = stack
            .entries()
            .iter()
            .map(|e| e.route.label())
            .collect::<Vec<_>>()
            .join("  →  ");

        let back_btn = button(" ← Back ")
            .disabled(!stack.can_pop())
            .on_click(move || {
                nav.update(|s| {
                    s.pop();
                });
            });

        let screen = nav_host_settled(stack, move |entry| match entry.route {
            BankRoute::Login => VStack::new(12.0)
                .push(Text::new("Sign In").font_size(20.0).bold())
                .push(
                    button("Continue to OTP")
                        .style(ButtonStyle::Primary)
                        .on_click(move || {
                            nav.update(|s| {
                                s.push(BankRoute::Otp);
                            });
                        }),
                ),
            BankRoute::Otp => VStack::new(12.0)
                .push(Text::new("Verify 6-digit OTP").font_size(20.0).bold())
                .push(Text::new("Verifying calls reset(Dashboard) — Back won't return here.").muted())
                .push(
                    button("Verify & Enter Dashboard")
                        .style(ButtonStyle::Primary)
                        .on_click(move || {
                            nav.update(|s| {
                                s.reset(BankRoute::Dashboard);
                            });
                        }),
                ),
            BankRoute::Dashboard => VStack::new(12.0)
                .push(Text::new("Account Dashboard").font_size(20.0).bold())
                .push(
                    HStack::new(10.0)
                        .push(
                            button("Start Transfer")
                                .style(ButtonStyle::Primary)
                                .on_click(move || {
                                    nav.update(|s| {
                                        s.push(BankRoute::Transfer);
                                    });
                                }),
                        )
                        .push(button("Log Out").on_click(move || {
                            nav.update(|s| {
                                s.reset(BankRoute::Login);
                            });
                        })),
                ),
            BankRoute::Transfer => VStack::new(12.0)
                .push(Text::new("Step 1: Transfer Amount ($250)").font_size(18.0).bold())
                .push(
                    button("Review Transfer")
                        .style(ButtonStyle::Primary)
                        .on_click(move || {
                            nav.update(|s| {
                                s.push(BankRoute::Review);
                            });
                        }),
                ),
            BankRoute::Review => VStack::new(12.0)
                .push(Text::new("Step 2: Review Details").font_size(18.0).bold())
                .push(
                    button("Proceed to Confirm")
                        .style(ButtonStyle::Primary)
                        .on_click(move || {
                            nav.update(|s| {
                                s.push(BankRoute::Confirm);
                            });
                        }),
                ),
            BankRoute::Confirm => VStack::new(12.0)
                .push(Text::new("Step 3: Confirm & Send").font_size(18.0).bold())
                .push(
                    Text::new("Submitting collapses Transfer/Review/Confirm into Receipt #1042.")
                        .muted(),
                )
                .push(
                    button("Send $250")
                        .style(ButtonStyle::Primary)
                        .on_click(move || {
                            nav.update(|s| {
                                s.pop_up_to_and_push(
                                    |r| *r == BankRoute::Dashboard,
                                    false,
                                    BankRoute::Receipt(1042),
                                );
                            });
                        }),
                ),
            BankRoute::Receipt(id) => VStack::new(12.0)
                .push(Text::new(format!("Transfer Complete — Receipt #{id}")).font_size(18.0).bold())
                .push(Text::new("Press ← Back to jump straight to Dashboard.").muted())
                .push(
                    button("Done")
                        .style(ButtonStyle::Primary)
                        .on_click(move || {
                            nav.update(|s| {
                                s.pop_to_root();
                            });
                        }),
                ),
        });

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(back_btn)
                    .push(Text::new(format!("Stack: {breadcrumb}")).font_size(13.0).muted()),
            )
            .push(divider())
            .push(screen)
            .pad(24.0)
        })
    });
}
