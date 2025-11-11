use anyhow::Result;
use aws_sdk_cloudwatchlogs::Client;
use crossterm::{
    ExecutableCommand,
    event::{self, Event, KeyCode, KeyEventKind},
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
};
use std::io::{self, stdout};

#[derive(Debug, Clone, PartialEq)]
enum ViewMode {
    GroupList,
    EventList,
    EventDetail,
}

#[derive(Debug, Clone, PartialEq)]
enum FilterField {
    Pattern,
    StartTime,
    EndTime,
}

#[derive(Debug, Clone)]
struct LogGroup {
    name: String,
    stored_bytes: Option<i64>,
}

#[derive(Debug, Clone)]
struct LogEvent {
    log_stream_name: String,
    timestamp: Option<i64>,
    message: String,
}

pub struct App {
    view_mode: ViewMode,
    log_groups: Vec<LogGroup>,
    log_events: Vec<LogEvent>,
    list_state: ListState,
    should_quit: bool,
    selected_log_group: Option<String>,
    selected_log_event: Option<LogEvent>,
    search_mode: bool,
    search_query: String,
    filter_mode: bool,
    filter_field: FilterField,
    log_group_filter: String,
    log_event_filter: String,
    start_time_filter: String,
    end_time_filter: String,
    next_token: Option<String>,
    previous_tokens: Vec<Option<String>>,
    current_page: usize,
    is_loading: bool,
    error_message: Option<String>,
    current_time_range_end: Option<i64>,
    previous_time_range_ends: Vec<Option<i64>>,
}

impl App {
    async fn new(client: &Client) -> Result<Self> {
        let mut app = Self {
            view_mode: ViewMode::GroupList,
            log_groups: Vec::new(),
            log_events: Vec::new(),
            list_state: ListState::default(),
            should_quit: false,
            selected_log_group: None,
            selected_log_event: None,
            search_mode: false,
            search_query: String::new(),
            filter_mode: false,
            filter_field: FilterField::Pattern,
            log_group_filter: String::new(),
            log_event_filter: String::new(),
            start_time_filter: String::new(),
            end_time_filter: String::new(),
            next_token: None,
            previous_tokens: Vec::new(),
            current_page: 1,
            is_loading: false,
            error_message: None,
            current_time_range_end: None,
            previous_time_range_ends: Vec::new(),
        };

        app.load_log_groups(client, None).await?;
        Ok(app)
    }

    async fn load_log_groups(&mut self, client: &Client, token: Option<String>) -> Result<()> {
        self.is_loading = true;
        self.error_message = None;

        let pattern = if self.log_group_filter.is_empty() {
            None
        } else {
            Some(self.log_group_filter.clone())
        };

        let result = crate::aws::cloudwatch::list_log_groups(client, pattern, 50, token).await;

        self.is_loading = false;

        match result {
            Ok(output) => {
                self.log_groups = output
                    .log_groups
                    .iter()
                    .map(|lg| LogGroup {
                        name: lg.log_group_name.clone().unwrap_or_default(),
                        stored_bytes: lg.stored_bytes,
                    })
                    .collect();

                self.next_token = output.next_token.clone();

                if !self.log_groups.is_empty() {
                    self.list_state.select(Some(0));
                } else {
                    self.list_state.select(None);
                }

                Ok(())
            }
            Err(e) => {
                self.error_message = Some(format!("Failed to load log groups: {}", e));
                self.log_groups.clear();
                self.list_state.select(None);
                Err(e)
            }
        }
    }

    async fn next_page(&mut self, client: &Client) -> Result<()> {
        match self.view_mode {
            ViewMode::GroupList => {
                if let Some(token) = self.next_token.clone() {
                    self.previous_tokens.push(Some(token.clone()));
                    self.current_page += 1;
                    self.load_log_groups(client, Some(token)).await?;
                }
            }
            ViewMode::EventList => {
                // For event list, use time-range-based pagination
                // Always allow going to next page (older logs)
                if let Some(log_group) = self.selected_log_group.clone() {
                    // Save current end time for going back
                    self.previous_time_range_ends
                        .push(self.current_time_range_end);
                    self.current_page += 1;

                    // Load older logs (current_time_range_end becomes the new end_time)
                    self.load_log_events(client, &log_group, self.current_time_range_end)
                        .await?;
                }
            }
            ViewMode::EventDetail => {
                // No pagination in detail view
            }
        }
        Ok(())
    }

    async fn previous_page(&mut self, client: &Client) -> Result<()> {
        match self.view_mode {
            ViewMode::GroupList => {
                if self.previous_tokens.pop().is_some() {
                    self.current_page = self.current_page.saturating_sub(1).max(1);
                    let prev_token = if self.previous_tokens.is_empty() {
                        None
                    } else {
                        self.previous_tokens.last().cloned().flatten()
                    };
                    self.load_log_groups(client, prev_token).await?;
                }
            }
            ViewMode::EventList => {
                if let Some(prev_time_range_end) = self.previous_time_range_ends.pop() {
                    self.current_page = self.current_page.saturating_sub(1).max(1);

                    if let Some(log_group) = self.selected_log_group.clone() {
                        // Load newer logs (go back to previous time range)
                        self.load_log_events(client, &log_group, prev_time_range_end)
                            .await?;
                    }
                }
            }
            ViewMode::EventDetail => {
                // No pagination in detail view
            }
        }
        Ok(())
    }

    async fn apply_filter(&mut self, client: &Client) -> Result<()> {
        // Reset pagination when applying filter
        self.next_token = None;
        self.previous_tokens.clear();
        self.current_time_range_end = None;
        self.previous_time_range_ends.clear();
        self.current_page = 1;

        // Reload log groups with the filter
        self.load_log_groups(client, None).await?;

        Ok(())
    }

    async fn load_log_events(
        &mut self,
        client: &Client,
        log_group_name: &str,
        time_range_end: Option<i64>,
    ) -> Result<()> {
        self.is_loading = true;
        self.error_message = None;

        // Check if user has specified custom time filters
        let user_start_time = parse_time_string(&self.start_time_filter);
        let user_end_time = parse_time_string(&self.end_time_filter);

        // Calculate time range
        let (start_time, end_time) = if user_start_time.is_some() || user_end_time.is_some() {
            // Use user-specified time range
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64;

            let end = user_end_time.unwrap_or(now);
            let start = user_start_time;

            (start, Some(end))
        } else if let Some(end) = time_range_end {
            // For pagination: end is specified, start is 1 hour before
            const ONE_HOUR_MS: i64 = 60 * 60 * 1000;
            (Some(end - ONE_HOUR_MS), Some(end))
        } else {
            // First page: get last 1 hour (end = now, start = 1 hour ago)
            const ONE_HOUR_MS: i64 = 60 * 60 * 1000;
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64;
            (Some(now - ONE_HOUR_MS), Some(now))
        };

        // Store the current time range for pagination
        // Don't update pagination range if user has custom filters
        if user_start_time.is_none() && user_end_time.is_none() {
            self.current_time_range_end = start_time; // Next page will use this as end_time
        }

        let filter_pattern = if self.log_event_filter.is_empty() {
            None
        } else {
            Some(self.log_event_filter.clone())
        };

        let result = crate::aws::cloudwatch::filter_log_events(
            client,
            log_group_name.to_string(),
            filter_pattern,
            start_time,
            end_time,
            50,   // limit
            None, // Don't use next_token for time-based pagination
        )
        .await;

        self.is_loading = false;

        match result {
            Ok(output) => {
                self.log_events = output
                    .events
                    .iter()
                    .map(|event| LogEvent {
                        log_stream_name: event.log_stream_name.clone().unwrap_or_default(),
                        timestamp: event.timestamp,
                        message: event.message.clone().unwrap_or_default(),
                    })
                    .collect();

                // Sort by timestamp descending (newest first)
                self.log_events
                    .sort_by(|a, b| match (b.timestamp, a.timestamp) {
                        (Some(b_ts), Some(a_ts)) => b_ts.cmp(&a_ts),
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => std::cmp::Ordering::Equal,
                    });

                self.next_token = output.next_token.clone();

                if !self.log_events.is_empty() {
                    self.list_state.select(Some(0));
                } else {
                    self.list_state.select(None);
                }

                Ok(())
            }
            Err(e) => {
                self.error_message = Some(format!("Failed to load log events: {}", e));
                self.log_events.clear();
                self.list_state.select(None);
                Err(e)
            }
        }
    }

    async fn select(&mut self, client: &Client) -> Result<()> {
        match self.view_mode {
            ViewMode::GroupList => {
                let filtered = self.filtered_log_groups();
                if let Some(i) = self.list_state.selected()
                    && i < filtered.len()
                {
                    let log_group_name = filtered[i].name.clone();

                    self.selected_log_group = Some(log_group_name.clone());

                    // Switch to log event view
                    self.view_mode = ViewMode::EventList;
                    self.search_query.clear();
                    self.search_mode = false;
                    self.log_event_filter.clear();
                    self.start_time_filter.clear();
                    self.end_time_filter.clear();
                    self.filter_field = FilterField::Pattern;
                    self.next_token = None;
                    self.previous_tokens.clear();
                    self.current_time_range_end = None;
                    self.previous_time_range_ends.clear();
                    self.current_page = 1;

                    // Load log events (None = get latest 1 hour)
                    self.load_log_events(client, &log_group_name, None).await?;
                }
            }
            ViewMode::EventList => {
                let filtered = self.filtered_log_events();
                if let Some(i) = self.list_state.selected()
                    && i < filtered.len()
                {
                    self.selected_log_event = Some(filtered[i].clone());
                    self.view_mode = ViewMode::EventDetail;
                }
            }
            ViewMode::EventDetail => {
                // Already in detail view
            }
        }
        Ok(())
    }

    fn go_back(&mut self) {
        match self.view_mode {
            ViewMode::EventDetail => {
                self.view_mode = ViewMode::EventList;
                self.selected_log_event = None;
            }
            ViewMode::EventList => {
                self.view_mode = ViewMode::GroupList;
                self.log_events.clear();
                self.search_query.clear();
                self.search_mode = false;
                self.log_event_filter.clear();
                self.start_time_filter.clear();
                self.end_time_filter.clear();
                self.filter_field = FilterField::Pattern;
                self.next_token = None;
                self.previous_tokens.clear();
                self.current_time_range_end = None;
                self.previous_time_range_ends.clear();
                self.current_page = 1;
                self.update_selection_after_filter();
            }
            ViewMode::GroupList => {
                // Already at top level
            }
        }
    }

    fn filtered_log_groups(&self) -> Vec<&LogGroup> {
        if self.search_query.is_empty() {
            self.log_groups.iter().collect()
        } else {
            let query = self.search_query.to_lowercase();
            self.log_groups
                .iter()
                .filter(|lg| lg.name.to_lowercase().contains(&query))
                .collect()
        }
    }

    fn filtered_log_events(&self) -> Vec<&LogEvent> {
        if self.search_query.is_empty() {
            self.log_events.iter().collect()
        } else {
            let query = self.search_query.to_lowercase();
            self.log_events
                .iter()
                .filter(|event| {
                    event.message.to_lowercase().contains(&query)
                        || event.log_stream_name.to_lowercase().contains(&query)
                })
                .collect()
        }
    }

    fn update_selection_after_filter(&mut self) {
        let filtered_count = match self.view_mode {
            ViewMode::GroupList => self.filtered_log_groups().len(),
            ViewMode::EventList => self.filtered_log_events().len(),
            ViewMode::EventDetail => return, // No filtering in detail view
        };

        if filtered_count == 0 {
            self.list_state.select(None);
        } else if let Some(selected) = self.list_state.selected() {
            if selected >= filtered_count {
                self.list_state.select(Some(filtered_count - 1));
            }
        } else {
            self.list_state.select(Some(0));
        }
    }

    fn next_filtered(&mut self) {
        let filtered_count = match self.view_mode {
            ViewMode::GroupList => self.filtered_log_groups().len(),
            ViewMode::EventList => self.filtered_log_events().len(),
            ViewMode::EventDetail => return, // No navigation in detail view
        };

        if filtered_count == 0 {
            return;
        }

        let i = match self.list_state.selected() {
            Some(i) => {
                if i >= filtered_count - 1 {
                    0
                } else {
                    i + 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn previous_filtered(&mut self) {
        let filtered_count = match self.view_mode {
            ViewMode::GroupList => self.filtered_log_groups().len(),
            ViewMode::EventList => self.filtered_log_events().len(),
            ViewMode::EventDetail => return, // No navigation in detail view
        };

        if filtered_count == 0 {
            return;
        }

        let i = match self.list_state.selected() {
            Some(i) => {
                if i == 0 {
                    filtered_count - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }
}

pub async fn run_tui(client: &Client) -> Result<Option<String>> {
    enable_raw_mode()?;
    stdout().execute(EnterAlternateScreen)?;

    let terminal_result = Terminal::new(CrosstermBackend::new(stdout()));
    let mut terminal = match terminal_result {
        Ok(t) => t,
        Err(e) => {
            let _ = disable_raw_mode();
            let _ = stdout().execute(LeaveAlternateScreen);
            return Err(e.into());
        }
    };

    let app_result = App::new(client).await;
    let mut app = match app_result {
        Ok(a) => a,
        Err(e) => {
            let _ = disable_raw_mode();
            let _ = stdout().execute(LeaveAlternateScreen);
            eprintln!("Failed to initialize: {}", e);
            return Err(e);
        }
    };

    let result = run_app(&mut terminal, &mut app, client).await;

    let _ = disable_raw_mode();
    let _ = stdout().execute(LeaveAlternateScreen);

    if let Err(e) = result {
        eprintln!("Error during execution: {}", e);
        return Err(e.into());
    }

    let selected_log_group = if let Some(i) = app.list_state.selected() {
        let filtered = app.filtered_log_groups();
        if i < filtered.len() {
            Some(filtered[i].name.clone())
        } else {
            None
        }
    } else {
        None
    };

    Ok(selected_log_group)
}

async fn run_app<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    client: &Client,
) -> io::Result<()> {
    loop {
        terminal.draw(|f| ui(f, app))?;

        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            if app.search_mode {
                match key.code {
                    KeyCode::Esc => {
                        app.search_mode = false;
                        app.search_query.clear();
                        app.update_selection_after_filter();
                    }
                    KeyCode::Enter => {
                        app.search_mode = false;
                    }
                    KeyCode::Char(c) => {
                        app.search_query.push(c);
                        app.update_selection_after_filter();
                    }
                    KeyCode::Backspace => {
                        app.search_query.pop();
                        app.update_selection_after_filter();
                    }
                    KeyCode::Down | KeyCode::Up => {
                        if key.code == KeyCode::Down {
                            app.next_filtered();
                        } else {
                            app.previous_filtered();
                        }
                    }
                    _ => {}
                }
            } else if app.filter_mode {
                match key.code {
                    KeyCode::Esc => {
                        app.filter_mode = false;
                        match app.view_mode {
                            ViewMode::GroupList => app.log_group_filter.clear(),
                            ViewMode::EventList => {
                                app.log_event_filter.clear();
                                app.start_time_filter.clear();
                                app.end_time_filter.clear();
                            }
                            ViewMode::EventDetail => {}
                        }
                        app.filter_field = FilterField::Pattern;
                    }
                    KeyCode::Tab => {
                        if app.view_mode == ViewMode::EventList {
                            app.filter_field = match app.filter_field {
                                FilterField::Pattern => FilterField::StartTime,
                                FilterField::StartTime => FilterField::EndTime,
                                FilterField::EndTime => FilterField::Pattern,
                            };
                        }
                    }
                    KeyCode::BackTab => {
                        if app.view_mode == ViewMode::EventList {
                            app.filter_field = match app.filter_field {
                                FilterField::Pattern => FilterField::EndTime,
                                FilterField::StartTime => FilterField::Pattern,
                                FilterField::EndTime => FilterField::StartTime,
                            };
                        }
                    }
                    KeyCode::Enter => {
                        app.filter_mode = false;
                        app.filter_field = FilterField::Pattern;
                        match app.view_mode {
                            ViewMode::GroupList => {
                                let _ = app.apply_filter(client).await;
                            }
                            ViewMode::EventList => {
                                if let Some(log_group) = app.selected_log_group.clone() {
                                    // Reset pagination when applying filter
                                    app.next_token = None;
                                    app.previous_tokens.clear();
                                    app.current_time_range_end = None;
                                    app.previous_time_range_ends.clear();
                                    app.current_page = 1;
                                    let _ = app.load_log_events(client, &log_group, None).await;
                                }
                            }
                            ViewMode::EventDetail => {}
                        }
                    }
                    KeyCode::Char(c) => match app.view_mode {
                        ViewMode::GroupList => app.log_group_filter.push(c),
                        ViewMode::EventList => match app.filter_field {
                            FilterField::Pattern => app.log_event_filter.push(c),
                            FilterField::StartTime => app.start_time_filter.push(c),
                            FilterField::EndTime => app.end_time_filter.push(c),
                        },
                        ViewMode::EventDetail => {}
                    },
                    KeyCode::Backspace => match app.view_mode {
                        ViewMode::GroupList => {
                            app.log_group_filter.pop();
                        }
                        ViewMode::EventList => match app.filter_field {
                            FilterField::Pattern => {
                                app.log_event_filter.pop();
                            }
                            FilterField::StartTime => {
                                app.start_time_filter.pop();
                            }
                            FilterField::EndTime => {
                                app.end_time_filter.pop();
                            }
                        },
                        ViewMode::EventDetail => {}
                    },
                    _ => {}
                }
            } else {
                match key.code {
                    KeyCode::Char('q') => {
                        app.should_quit = true;
                    }
                    KeyCode::Char('s') => {
                        if app.view_mode != ViewMode::EventDetail {
                            app.search_mode = true;
                        }
                    }
                    KeyCode::Char('f') => {
                        if app.view_mode != ViewMode::EventDetail {
                            app.filter_mode = true;
                        }
                    }
                    KeyCode::Char('n') => {
                        let can_go_next = match app.view_mode {
                            ViewMode::GroupList => app.next_token.is_some(),
                            ViewMode::EventList => true, // Can always go to older logs
                            ViewMode::EventDetail => false,
                        };
                        if can_go_next {
                            let _ = app.next_page(client).await;
                        }
                    }
                    KeyCode::Char('p') => {
                        let can_go_prev = match app.view_mode {
                            ViewMode::GroupList => !app.previous_tokens.is_empty(),
                            ViewMode::EventList => !app.previous_time_range_ends.is_empty(),
                            ViewMode::EventDetail => false,
                        };
                        if can_go_prev {
                            let _ = app.previous_page(client).await;
                        }
                    }
                    KeyCode::Esc => {
                        if app.view_mode == ViewMode::EventDetail {
                            app.go_back();
                        } else {
                            let current_filter_empty = match app.view_mode {
                                ViewMode::GroupList => app.log_group_filter.is_empty(),
                                ViewMode::EventList => app.log_event_filter.is_empty(),
                                ViewMode::EventDetail => true,
                            };

                            if !current_filter_empty {
                                match app.view_mode {
                                    ViewMode::GroupList => {
                                        app.log_group_filter.clear();
                                        let _ = app.apply_filter(client).await;
                                    }
                                    ViewMode::EventList => {
                                        app.log_event_filter.clear();
                                        app.start_time_filter.clear();
                                        app.end_time_filter.clear();
                                        app.filter_field = FilterField::Pattern;
                                        if let Some(log_group) = app.selected_log_group.clone() {
                                            app.next_token = None;
                                            app.previous_tokens.clear();
                                            app.current_time_range_end = None;
                                            app.previous_time_range_ends.clear();
                                            app.current_page = 1;
                                            let _ =
                                                app.load_log_events(client, &log_group, None).await;
                                        }
                                    }
                                    ViewMode::EventDetail => {}
                                }
                            } else if !app.search_query.is_empty() {
                                app.search_query.clear();
                                app.update_selection_after_filter();
                            } else if app.view_mode == ViewMode::EventList {
                                app.go_back();
                            }
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        app.next_filtered();
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        app.previous_filtered();
                    }
                    KeyCode::Enter => {
                        let _ = app.select(client).await;
                    }
                    _ => {}
                }
            }
        }

        if app.should_quit {
            break;
        }
    }

    Ok(())
}

fn ui(f: &mut Frame, app: &mut App) {
    let current_filter = match app.view_mode {
        ViewMode::GroupList => &app.log_group_filter,
        ViewMode::EventList => &app.log_event_filter,
        ViewMode::EventDetail => &app.log_event_filter,
    };

    let chunks = if app.search_mode || !app.search_query.is_empty() || !current_filter.is_empty() {
        Layout::default()
            .direction(Direction::Vertical)
            .margin(2)
            .constraints([
                Constraint::Length(3),
                Constraint::Length(3),
                Constraint::Min(0),
                Constraint::Length(3),
            ])
            .split(f.area())
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .margin(2)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(0),
                Constraint::Length(3),
            ])
            .split(f.area())
    };

    render_header(f, chunks[0], app);

    if app.search_mode || !app.search_query.is_empty() || !current_filter.is_empty() {
        render_search_input(f, chunks[1], app);
        match app.view_mode {
            ViewMode::GroupList => render_log_group_list(f, chunks[2], app),
            ViewMode::EventList | ViewMode::EventDetail => render_log_event_list(f, chunks[2], app),
        }
        render_footer(f, chunks[3], app);
    } else {
        match app.view_mode {
            ViewMode::GroupList => render_log_group_list(f, chunks[1], app),
            ViewMode::EventList | ViewMode::EventDetail => render_log_event_list(f, chunks[1], app),
        }
        render_footer(f, chunks[2], app);
    }

    // Render filter modal on top if in filter mode
    if app.filter_mode {
        render_filter_modal(f, app);
    }

    // Render log event detail modal on top if in detail view mode
    if app.view_mode == ViewMode::EventDetail {
        render_log_event_detail_modal(f, app);
    }
}

fn render_header(f: &mut Frame, area: Rect, app: &App) {
    let title = match app.view_mode {
        ViewMode::GroupList => {
            if app.is_loading {
                format!(
                    "CloudWatch Log Groups - Loading... (Page {})",
                    app.current_page
                )
            } else {
                format!("CloudWatch Log Groups (Page {})", app.current_page)
            }
        }
        ViewMode::EventList | ViewMode::EventDetail => {
            let log_group = app.selected_log_group.as_deref().unwrap_or("Unknown");
            if app.is_loading {
                format!(
                    "Log Events in {} - Loading... (Page {})",
                    log_group, app.current_page
                )
            } else {
                format!("Log Events in {} (Page {})", log_group, app.current_page)
            }
        }
    };

    let header = Paragraph::new(title)
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .block(Block::default().borders(Borders::ALL));
    f.render_widget(header, area);
}

fn render_search_input(f: &mut Frame, area: Rect, app: &App) {
    let current_filter = match app.view_mode {
        ViewMode::GroupList => &app.log_group_filter,
        ViewMode::EventList => &app.log_event_filter,
        ViewMode::EventDetail => &app.log_event_filter,
    };

    let (search_text, style, title) = if app.filter_mode {
        (
            format!("Filter: {}█", current_filter),
            Style::default().fg(Color::Blue),
            "Filter",
        )
    } else if app.search_mode {
        (
            format!("Search: {}█", app.search_query),
            Style::default().fg(Color::Yellow),
            "Search",
        )
    } else if !current_filter.is_empty() {
        (
            format!("Filter: {}", current_filter),
            Style::default().fg(Color::Blue),
            "Filter",
        )
    } else if !app.search_query.is_empty() {
        (
            format!("Filter: {}", app.search_query),
            Style::default().fg(Color::Green),
            "Search",
        )
    } else {
        return;
    };

    let search_input = Paragraph::new(search_text)
        .style(style)
        .block(Block::default().borders(Borders::ALL).title(title));

    f.render_widget(search_input, area);
}

fn render_log_group_list(f: &mut Frame, area: Rect, app: &mut App) {
    if let Some(error_msg) = &app.error_message {
        let error = Paragraph::new(error_msg.as_str())
            .style(Style::default().fg(Color::Red))
            .block(Block::default().borders(Borders::ALL).title("Error"));
        f.render_widget(error, area);
        return;
    }

    let filtered_log_groups = app.filtered_log_groups();

    let items: Vec<ListItem> = filtered_log_groups
        .iter()
        .map(|lg| {
            let size_display = if let Some(bytes) = lg.stored_bytes {
                format_bytes(bytes)
            } else {
                "N/A".to_string()
            };

            let content = vec![Line::from(vec![
                Span::styled(
                    format!("{} ", lg.name),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("({})", size_display),
                    Style::default().fg(Color::Gray),
                ),
            ])];
            ListItem::new(content)
        })
        .collect();

    let title = if !app.search_query.is_empty() {
        format!(
            "Log Groups ({}/{}) - Page {}",
            filtered_log_groups.len(),
            app.log_groups.len(),
            app.current_page
        )
    } else {
        format!(
            "Log Groups ({}) - Page {}",
            app.log_groups.len(),
            app.current_page
        )
    };

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(">> ");

    f.render_stateful_widget(list, area, &mut app.list_state);
}

fn render_log_event_list(f: &mut Frame, area: Rect, app: &mut App) {
    if let Some(error_msg) = &app.error_message {
        let error = Paragraph::new(error_msg.as_str())
            .style(Style::default().fg(Color::Red))
            .block(Block::default().borders(Borders::ALL).title("Error"));
        f.render_widget(error, area);
        return;
    }

    let filtered_log_events: Vec<_> = app
        .filtered_log_events()
        .iter()
        .map(|event| (*event).clone())
        .collect();

    let items: Vec<ListItem> = filtered_log_events
        .iter()
        .map(|event| {
            let timestamp_display = if let Some(ts) = event.timestamp {
                format_timestamp(ts)
            } else {
                "N/A".to_string()
            };

            // Truncate long messages for list view
            let message_preview = if event.message.len() > 100 {
                format!("{}...", &event.message[..100])
            } else {
                event.message.clone()
            };

            let content = vec![
                Line::from(vec![
                    Span::styled(
                        format!("[{}] ", timestamp_display),
                        Style::default().fg(Color::Yellow),
                    ),
                    Span::styled(&event.log_stream_name, Style::default().fg(Color::Cyan)),
                ]),
                Line::from(vec![Span::styled(
                    message_preview,
                    Style::default().fg(Color::White),
                )]),
            ];
            ListItem::new(content)
        })
        .collect();

    let title = if !app.search_query.is_empty() {
        format!(
            "Log Events ({}/{}) - Page {}",
            filtered_log_events.len(),
            app.log_events.len(),
            app.current_page
        )
    } else {
        format!(
            "Log Events ({}) - Page {}",
            app.log_events.len(),
            app.current_page
        )
    };

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(">> ");

    f.render_stateful_widget(list, area, &mut app.list_state);
}

fn render_footer(f: &mut Frame, area: Rect, app: &App) {
    let current_filter = match app.view_mode {
        ViewMode::GroupList => &app.log_group_filter,
        ViewMode::EventList => &app.log_event_filter,
        ViewMode::EventDetail => &app.log_event_filter,
    };

    let footer_text = if app.search_mode {
        "Type to search | Enter: Exit search | Esc: Clear & Exit | ↑/↓: Navigate".to_string()
    } else if !current_filter.is_empty() || !app.search_query.is_empty() {
        match app.view_mode {
            ViewMode::GroupList => format!(
                "f: Filter | s: Search | Esc: Clear | ↑/k: Up | ↓/j: Down | Enter: Select | q: Quit{}{}",
                if !app.previous_tokens.is_empty() {
                    " | p: Prev"
                } else {
                    ""
                },
                if app.next_token.is_some() {
                    " | n: Next"
                } else {
                    ""
                }
            ),
            ViewMode::EventList => format!(
                "f: Filter | s: Search | Esc: Clear/Back | ↑/k: Up | ↓/j: Down | Enter: Select | q: Quit{} | n: Next",
                if !app.previous_time_range_ends.is_empty() {
                    " | p: Prev"
                } else {
                    ""
                }
            ),
            ViewMode::EventDetail => "Esc: Close | q: Quit".to_string(),
        }
    } else {
        match app.view_mode {
            ViewMode::GroupList => format!(
                "f: Filter | s: Search | ↑/k: Up | ↓/j: Down | Enter: Select | q: Quit{}{}",
                if !app.previous_tokens.is_empty() {
                    " | p: Prev page"
                } else {
                    ""
                },
                if app.next_token.is_some() {
                    " | n: Next page"
                } else {
                    ""
                }
            ),
            ViewMode::EventList => format!(
                "f: Filter | s: Search | ↑/k: Up | ↓/j: Down | Enter: Select | Esc: Back | q: Quit{} | n: Next page",
                if !app.previous_time_range_ends.is_empty() {
                    " | p: Prev page"
                } else {
                    ""
                }
            ),
            ViewMode::EventDetail => "Esc: Close | q: Quit".to_string(),
        }
    };

    let footer = Paragraph::new(footer_text)
        .style(Style::default().fg(Color::Gray))
        .block(Block::default().borders(Borders::ALL));
    f.render_widget(footer, area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

fn render_filter_modal(f: &mut Frame, app: &App) {
    use ratatui::widgets::Clear;

    let area = centered_rect(80, 70, f.area());

    // Clear the background area to make modal opaque
    f.render_widget(Clear, area);

    // Add a black background
    let background = Block::default().style(Style::default().bg(Color::Black));
    f.render_widget(background, area);

    let chunks = if app.view_mode == ViewMode::EventList {
        Layout::default()
            .direction(Direction::Vertical)
            .margin(1)
            .constraints([
                Constraint::Length(3), // Title
                Constraint::Length(6), // Description
                Constraint::Length(6), // Examples
                Constraint::Length(3), // Pattern Input
                Constraint::Length(3), // Start Time Input
                Constraint::Length(3), // End Time Input
                Constraint::Length(1), // Footer
            ])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .margin(1)
            .constraints([
                Constraint::Length(3), // Title
                Constraint::Length(6), // Description
                Constraint::Length(6), // Examples
                Constraint::Length(3), // Input
                Constraint::Length(1), // Footer
            ])
            .split(area)
    };

    let (title_text, description_text, examples_text) = match app.view_mode {
        ViewMode::GroupList => (
            "CloudWatch Log Group Filter",
            "Filter log groups using AWS CloudWatch pattern matching.\n\
            Use regex patterns (^ for prefix, | for multiple patterns).",
            "^/aws/lambda/         (prefix match)\n\
            /aws/lambda/my-func   (exact match)\n\
            ^/aws/lambda/|^/ecs/  (multiple patterns)",
        ),
        ViewMode::EventList => (
            "CloudWatch Log Event Filter",
            "Filter log events using pattern and time range.\n\
            Pattern: AWS CloudWatch Logs filter syntax\n\
            Period: Relative time (1h, 30m, 7d) or absolute (2025-01-01T10:00:00)",
            "Pattern: [ERROR], [level=ERROR], { $.level = \"ERROR\" }\n\
            Period: 1h (last hour), 30m (last 30 min), 2h30m (2.5 hours)\n\
            Absolute: 2025-01-01, 2025-01-01T10:00:00",
        ),
        ViewMode::EventDetail => (
            "CloudWatch Log Event Filter",
            "Filter log events using AWS CloudWatch Logs filter pattern.\n\
            Use pattern syntax to match log events.",
            "[ERROR]               (contains ERROR)\n\
            [level=ERROR]         (structured log)\n\
            { $.level = \"ERROR\" }  (JSON filter)",
        ),
    };

    // Title
    let title = Paragraph::new(title_text)
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .alignment(ratatui::layout::Alignment::Center)
        .block(Block::default().borders(Borders::ALL));
    f.render_widget(title, chunks[0]);

    // Description
    let description = Paragraph::new(description_text)
        .style(Style::default().fg(Color::White))
        .block(Block::default().borders(Borders::ALL).title("Description"));
    f.render_widget(description, chunks[1]);

    // Examples
    let examples = Paragraph::new(examples_text)
        .style(Style::default().fg(Color::Green))
        .block(Block::default().borders(Borders::ALL).title("Examples"));
    f.render_widget(examples, chunks[2]);

    // Input fields
    if app.view_mode == ViewMode::EventList {
        // Pattern Input
        let pattern_style = if app.filter_field == FilterField::Pattern {
            Style::default()
                .fg(Color::Blue)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let pattern_text = if app.filter_field == FilterField::Pattern {
            format!("{}█", app.log_event_filter)
        } else {
            app.log_event_filter.clone()
        };
        let pattern_input = Paragraph::new(pattern_text)
            .style(pattern_style)
            .block(Block::default().borders(Borders::ALL).title("Pattern"));
        f.render_widget(pattern_input, chunks[3]);

        // Start Time Input
        let start_time_style = if app.filter_field == FilterField::StartTime {
            Style::default()
                .fg(Color::Blue)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let start_time_text = if app.filter_field == FilterField::StartTime {
            format!("{}█", app.start_time_filter)
        } else {
            app.start_time_filter.clone()
        };
        let start_time_input = Paragraph::new(start_time_text)
            .style(start_time_style)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("Start Time (e.g., 1h, 2025-01-01T10:00:00)"),
            );
        f.render_widget(start_time_input, chunks[4]);

        // End Time Input
        let end_time_style = if app.filter_field == FilterField::EndTime {
            Style::default()
                .fg(Color::Blue)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let end_time_text = if app.filter_field == FilterField::EndTime {
            format!("{}█", app.end_time_filter)
        } else {
            app.end_time_filter.clone()
        };
        let end_time_input = Paragraph::new(end_time_text).style(end_time_style).block(
            Block::default()
                .borders(Borders::ALL)
                .title("End Time (e.g., now, 2025-01-01T12:00:00)"),
        );
        f.render_widget(end_time_input, chunks[5]);

        // Footer
        let footer = Paragraph::new("Enter: Apply | Esc: Cancel | Tab: Next field | Type to enter")
            .style(Style::default().fg(Color::Gray))
            .alignment(ratatui::layout::Alignment::Center);
        f.render_widget(footer, chunks[6]);
    } else {
        // GroupList: Single input field
        let current_filter = &app.log_group_filter;
        let input_text = format!("{}█", current_filter);
        let input = Paragraph::new(input_text)
            .style(Style::default().fg(Color::Blue))
            .block(Block::default().borders(Borders::ALL).title("Pattern"));
        f.render_widget(input, chunks[3]);

        // Footer
        let footer = Paragraph::new("Enter: Apply Filter | Esc: Cancel | Type to enter pattern")
            .style(Style::default().fg(Color::Gray))
            .alignment(ratatui::layout::Alignment::Center);
        f.render_widget(footer, chunks[4]);
    }

    // Render the modal border
    let border = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Blue))
        .title(" Filter ")
        .title_alignment(ratatui::layout::Alignment::Center);
    f.render_widget(border, area);
}

fn render_log_event_detail_modal(f: &mut Frame, app: &App) {
    use ratatui::widgets::{Clear, Wrap};

    let area = centered_rect(90, 80, f.area());

    // Clear the background area to make modal opaque
    f.render_widget(Clear, area);

    // Add a black background
    let background = Block::default().style(Style::default().bg(Color::Black));
    f.render_widget(background, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3), // Title
            Constraint::Length(3), // Timestamp
            Constraint::Length(3), // Log stream name
            Constraint::Min(10),   // Message content
            Constraint::Length(1), // Footer
        ])
        .split(area);

    if let Some(event) = &app.selected_log_event {
        // Title
        let title = Paragraph::new("Log Event Details")
            .style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .alignment(ratatui::layout::Alignment::Center)
            .block(Block::default().borders(Borders::ALL));
        f.render_widget(title, chunks[0]);

        // Timestamp
        let timestamp_text = if let Some(ts) = event.timestamp {
            format!("Timestamp: {}", format_timestamp(ts))
        } else {
            "Timestamp: N/A".to_string()
        };
        let timestamp = Paragraph::new(timestamp_text)
            .style(Style::default().fg(Color::Yellow))
            .block(Block::default().borders(Borders::ALL));
        f.render_widget(timestamp, chunks[1]);

        // Log stream name
        let stream_name = Paragraph::new(format!("Log Stream: {}", event.log_stream_name))
            .style(Style::default().fg(Color::Cyan))
            .block(Block::default().borders(Borders::ALL));
        f.render_widget(stream_name, chunks[2]);

        // Message content with pretty-printing
        let formatted_message = format_log_message(&event.message);
        let message = Paragraph::new(formatted_message)
            .style(Style::default().fg(Color::White))
            .block(Block::default().borders(Borders::ALL).title("Message"))
            .wrap(Wrap { trim: false });
        f.render_widget(message, chunks[3]);

        // Footer
        let footer = Paragraph::new("Esc: Close | q: Quit")
            .style(Style::default().fg(Color::Gray))
            .alignment(ratatui::layout::Alignment::Center);
        f.render_widget(footer, chunks[4]);
    }

    // Render the modal border
    let border = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Blue))
        .title(" Log Event Detail ")
        .title_alignment(ratatui::layout::Alignment::Center);
    f.render_widget(border, area);
}

fn format_log_message(message: &str) -> String {
    // Try to parse as JSON and pretty-print
    if let Ok(json_value) = serde_json::from_str::<serde_json::Value>(message) {
        // Pretty-print with 2-space indentation
        serde_json::to_string_pretty(&json_value).unwrap_or_else(|_| message.to_string())
    } else {
        // Return as-is if not valid JSON
        message.to_string()
    }
}

fn format_timestamp(timestamp_ms: i64) -> String {
    use chrono::{DateTime, Utc};

    match DateTime::from_timestamp_millis(timestamp_ms) {
        Some(dt) => {
            let local_dt: DateTime<Utc> = dt;
            local_dt.format("%Y-%m-%d %H:%M:%S").to_string()
        }
        None => "N/A".to_string(),
    }
}

fn format_bytes(bytes: i64) -> String {
    const KB: i64 = 1024;
    const MB: i64 = KB * 1024;
    const GB: i64 = MB * 1024;
    const TB: i64 = GB * 1024;

    if bytes >= TB {
        format!("{:.2} TB", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

/// Parse time string and return Unix timestamp in milliseconds
/// Supports:
/// - Relative time: "1h", "30m", "7d", "2h30m" (from now)
/// - Absolute time: "2025-01-01", "2025-01-01T10:00:00"
/// - Special: "now"
fn parse_time_string(time_str: &str) -> Option<i64> {
    use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};

    let time_str = time_str.trim();

    if time_str.is_empty() {
        return None;
    }

    // Handle "now"
    if time_str.eq_ignore_ascii_case("now") {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis() as i64;
        return Some(now);
    }

    // Try to parse as relative time (e.g., "1h", "30m", "7d", "2h30m")
    if let Some(millis) = parse_relative_time(time_str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis() as i64;
        return Some(now - millis);
    }

    // Try to parse as ISO 8601 datetime with timezone
    if let Ok(dt) = DateTime::parse_from_rfc3339(time_str) {
        return Some(dt.timestamp_millis());
    }

    // Try to parse as naive datetime (assume UTC)
    if let Ok(ndt) = NaiveDateTime::parse_from_str(time_str, "%Y-%m-%dT%H:%M:%S") {
        let dt: DateTime<Utc> = DateTime::from_naive_utc_and_offset(ndt, Utc);
        return Some(dt.timestamp_millis());
    }

    // Try to parse as date only (assume 00:00:00 UTC)
    if let Ok(nd) = NaiveDate::parse_from_str(time_str, "%Y-%m-%d") {
        let ndt = nd.and_hms_opt(0, 0, 0)?;
        let dt: DateTime<Utc> = DateTime::from_naive_utc_and_offset(ndt, Utc);
        return Some(dt.timestamp_millis());
    }

    None
}

/// Parse relative time string and return milliseconds
/// Examples: "1h" -> 3600000, "30m" -> 1800000, "2h30m" -> 9000000
fn parse_relative_time(time_str: &str) -> Option<i64> {
    let mut total_ms: i64 = 0;
    let mut current_num = String::new();

    for ch in time_str.chars() {
        if ch.is_ascii_digit() {
            current_num.push(ch);
        } else if !current_num.is_empty() {
            let num: i64 = current_num.parse().ok()?;
            current_num.clear();

            let multiplier = match ch.to_ascii_lowercase() {
                'd' => 24 * 60 * 60 * 1000, // days
                'h' => 60 * 60 * 1000,      // hours
                'm' => 60 * 1000,           // minutes
                's' => 1000,                // seconds
                _ => return None,
            };

            total_ms += num * multiplier;
        } else {
            return None;
        }
    }

    if total_ms > 0 { Some(total_ms) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_relative_time_hours() {
        assert_eq!(parse_relative_time("1h"), Some(3600000));
        assert_eq!(parse_relative_time("2h"), Some(7200000));
        assert_eq!(parse_relative_time("24h"), Some(86400000));
    }

    #[test]
    fn test_parse_relative_time_minutes() {
        assert_eq!(parse_relative_time("1m"), Some(60000));
        assert_eq!(parse_relative_time("30m"), Some(1800000));
        assert_eq!(parse_relative_time("60m"), Some(3600000));
    }

    #[test]
    fn test_parse_relative_time_days() {
        assert_eq!(parse_relative_time("1d"), Some(86400000));
        assert_eq!(parse_relative_time("7d"), Some(604800000));
    }

    #[test]
    fn test_parse_relative_time_seconds() {
        assert_eq!(parse_relative_time("1s"), Some(1000));
        assert_eq!(parse_relative_time("60s"), Some(60000));
    }

    #[test]
    fn test_parse_relative_time_combined() {
        assert_eq!(parse_relative_time("1h30m"), Some(5400000)); // 90 minutes
        assert_eq!(parse_relative_time("2h30m"), Some(9000000)); // 150 minutes
        assert_eq!(parse_relative_time("1d12h"), Some(129600000)); // 36 hours
    }

    #[test]
    fn test_parse_relative_time_invalid() {
        assert_eq!(parse_relative_time(""), None);
        assert_eq!(parse_relative_time("invalid"), None);
        assert_eq!(parse_relative_time("1x"), None);
        assert_eq!(parse_relative_time("h"), None);
    }

    #[test]
    fn test_parse_time_string_relative() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;

        // Test 1 hour ago
        if let Some(ts) = parse_time_string("1h") {
            let diff = now - ts;
            assert!((diff - 3600000).abs() < 1000); // Within 1 second tolerance
        } else {
            panic!("Failed to parse '1h'");
        }

        // Test 30 minutes ago
        if let Some(ts) = parse_time_string("30m") {
            let diff = now - ts;
            assert!((diff - 1800000).abs() < 1000);
        } else {
            panic!("Failed to parse '30m'");
        }
    }

    #[test]
    fn test_parse_time_string_now() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;

        if let Some(ts) = parse_time_string("now") {
            assert!((ts - now).abs() < 1000); // Within 1 second
        } else {
            panic!("Failed to parse 'now'");
        }

        if let Some(ts) = parse_time_string("NOW") {
            assert!((ts - now).abs() < 1000);
        } else {
            panic!("Failed to parse 'NOW'");
        }
    }

    #[test]
    fn test_parse_time_string_absolute_date() {
        use chrono::{TimeZone, Utc};

        let expected = Utc
            .with_ymd_and_hms(2025, 1, 1, 0, 0, 0)
            .unwrap()
            .timestamp_millis();
        assert_eq!(parse_time_string("2025-01-01"), Some(expected));
    }

    #[test]
    fn test_parse_time_string_absolute_datetime() {
        use chrono::{TimeZone, Utc};

        let expected = Utc
            .with_ymd_and_hms(2025, 1, 1, 10, 30, 0)
            .unwrap()
            .timestamp_millis();
        assert_eq!(parse_time_string("2025-01-01T10:30:00"), Some(expected));
    }

    #[test]
    fn test_parse_time_string_empty() {
        assert_eq!(parse_time_string(""), None);
        assert_eq!(parse_time_string("   "), None);
    }

    #[test]
    fn test_parse_time_string_invalid() {
        assert_eq!(parse_time_string("invalid"), None);
        assert_eq!(parse_time_string("2025-13-01"), None); // Invalid month
        assert_eq!(parse_time_string("not-a-date"), None);
    }
}
