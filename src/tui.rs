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

#[derive(Debug, Clone)]
struct LogGroup {
    name: String,
    stored_bytes: Option<i64>,
}

pub struct App {
    log_groups: Vec<LogGroup>,
    list_state: ListState,
    should_quit: bool,
    search_mode: bool,
    search_query: String,
    filter_mode: bool,
    filter_query: String,
    next_token: Option<String>,
    previous_tokens: Vec<Option<String>>,
    current_page: usize,
    is_loading: bool,
    error_message: Option<String>,
}

impl App {
    async fn new(client: &Client) -> Result<Self> {
        let mut app = Self {
            log_groups: Vec::new(),
            list_state: ListState::default(),
            should_quit: false,
            search_mode: false,
            search_query: String::new(),
            filter_mode: false,
            filter_query: String::new(),
            next_token: None,
            previous_tokens: Vec::new(),
            current_page: 1,
            is_loading: false,
            error_message: None,
        };

        app.load_log_groups(client, None).await?;
        Ok(app)
    }

    async fn load_log_groups(&mut self, client: &Client, token: Option<String>) -> Result<()> {
        self.is_loading = true;
        self.error_message = None;

        let pattern = if self.filter_query.is_empty() {
            None
        } else {
            Some(self.filter_query.clone())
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
        if let Some(token) = self.next_token.clone() {
            self.previous_tokens.push(Some(token.clone()));
            self.current_page += 1;
            self.load_log_groups(client, Some(token)).await?;
        }
        Ok(())
    }

    async fn previous_page(&mut self, client: &Client) -> Result<()> {
        if self.previous_tokens.pop().is_some() {
            self.current_page = self.current_page.saturating_sub(1).max(1);
            let prev_token = if self.previous_tokens.is_empty() {
                None
            } else {
                self.previous_tokens.last().cloned().flatten()
            };
            self.load_log_groups(client, prev_token).await?;
        }
        Ok(())
    }

    async fn apply_filter(&mut self, client: &Client) -> Result<()> {
        // Reset pagination when applying filter
        self.next_token = None;
        self.previous_tokens.clear();
        self.current_page = 1;

        // Reload log groups with the filter
        self.load_log_groups(client, None).await?;

        Ok(())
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

    fn update_selection_after_filter(&mut self) {
        let filtered_count = self.filtered_log_groups().len();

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
        let filtered_count = self.filtered_log_groups().len();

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
        let filtered_count = self.filtered_log_groups().len();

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
                        app.filter_query.clear();
                    }
                    KeyCode::Enter => {
                        app.filter_mode = false;
                        let _ = app.apply_filter(client).await;
                    }
                    KeyCode::Char(c) => {
                        app.filter_query.push(c);
                    }
                    KeyCode::Backspace => {
                        app.filter_query.pop();
                    }
                    _ => {}
                }
            } else {
                match key.code {
                    KeyCode::Char('q') => {
                        app.should_quit = true;
                    }
                    KeyCode::Char('s') => {
                        app.search_mode = true;
                    }
                    KeyCode::Char('f') => {
                        app.filter_mode = true;
                    }
                    KeyCode::Char('n') => {
                        if app.next_token.is_some() {
                            let _ = app.next_page(client).await;
                        }
                    }
                    KeyCode::Char('p') => {
                        if !app.previous_tokens.is_empty() {
                            let _ = app.previous_page(client).await;
                        }
                    }
                    KeyCode::Esc => {
                        if !app.filter_query.is_empty() {
                            app.filter_query.clear();
                            let _ = app.apply_filter(client).await;
                        } else if !app.search_query.is_empty() {
                            app.search_query.clear();
                            app.update_selection_after_filter();
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        app.next_filtered();
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        app.previous_filtered();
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
    let chunks = if app.search_mode || !app.search_query.is_empty() || !app.filter_query.is_empty()
    {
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

    if app.search_mode || !app.search_query.is_empty() || !app.filter_query.is_empty() {
        render_search_input(f, chunks[1], app);
        render_log_group_list(f, chunks[2], app);
        render_footer(f, chunks[3], app);
    } else {
        render_log_group_list(f, chunks[1], app);
        render_footer(f, chunks[2], app);
    }

    // Render filter modal on top if in filter mode
    if app.filter_mode {
        render_filter_modal(f, app);
    }
}

fn render_header(f: &mut Frame, area: Rect, app: &App) {
    let title = if app.is_loading {
        format!(
            "CloudWatch Log Groups - Loading... (Page {})",
            app.current_page
        )
    } else {
        format!("CloudWatch Log Groups (Page {})", app.current_page)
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
    let (search_text, style, title) = if app.filter_mode {
        (
            format!("Filter (AWS): {}█", app.filter_query),
            Style::default().fg(Color::Blue),
            "AWS Filter",
        )
    } else if app.search_mode {
        (
            format!("Search: {}█", app.search_query),
            Style::default().fg(Color::Yellow),
            "Search",
        )
    } else if !app.filter_query.is_empty() {
        (
            format!("Filter (AWS): {}", app.filter_query),
            Style::default().fg(Color::Blue),
            "AWS Filter",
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

fn render_footer(f: &mut Frame, area: Rect, app: &App) {
    let footer_text = if app.search_mode {
        "Type to search | Enter: Exit search | Esc: Clear & Exit | ↑/↓: Navigate".to_string()
    } else if !app.filter_query.is_empty() || !app.search_query.is_empty() {
        format!(
            "f: Filter | s: Search | Esc: Clear | ↑/k: Up | ↓/j: Down | q: Quit{}{}",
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
        )
    } else {
        format!(
            "f: Filter | s: Search | ↑/k: Up | ↓/j: Down | q: Quit{}{}",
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
        )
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

    let area = centered_rect(80, 60, f.area());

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
            Constraint::Length(6), // Description
            Constraint::Length(6), // Examples
            Constraint::Length(3), // Input
            Constraint::Length(1), // Footer
        ])
        .split(area);

    // Title
    let title = Paragraph::new("CloudWatch Log Group Filter")
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .alignment(ratatui::layout::Alignment::Center)
        .block(Block::default().borders(Borders::ALL));
    f.render_widget(title, chunks[0]);

    // Description
    let description = Paragraph::new(
        "Filter log groups using AWS CloudWatch pattern matching.\n\
        Use regex patterns (^ for prefix, | for multiple patterns).",
    )
    .style(Style::default().fg(Color::White))
    .block(Block::default().borders(Borders::ALL).title("Description"));
    f.render_widget(description, chunks[1]);

    // Examples
    let examples = Paragraph::new(
        "^/aws/lambda/         (prefix match)\n\
        /aws/lambda/my-func   (exact match)\n\
        ^/aws/lambda/|^/ecs/  (multiple patterns)",
    )
    .style(Style::default().fg(Color::Green))
    .block(Block::default().borders(Borders::ALL).title("Examples"));
    f.render_widget(examples, chunks[2]);

    // Input
    let input_text = format!("{}█", app.filter_query);
    let input = Paragraph::new(input_text)
        .style(Style::default().fg(Color::Blue))
        .block(Block::default().borders(Borders::ALL).title("Pattern"));
    f.render_widget(input, chunks[3]);

    // Footer
    let footer = Paragraph::new("Enter: Apply Filter | Esc: Cancel | Type to enter pattern")
        .style(Style::default().fg(Color::Gray))
        .alignment(ratatui::layout::Alignment::Center);
    f.render_widget(footer, chunks[4]);

    // Render the modal border
    let border = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Blue))
        .title(" Filter ")
        .title_alignment(ratatui::layout::Alignment::Center);
    f.render_widget(border, area);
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
