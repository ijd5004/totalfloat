//! A static forecast chart from a project's stored trend values.

use std::fmt::Write as _;

use totalfloat_model::{DateTime, Minutes};

use super::{Point, ProjectTrend};
use crate::page::escape_html;

const LEFT: i64 = 144;
const RIGHT: i64 = 720;
const TOP: i64 = 28;
const LABEL_SPACE: i64 = 20;
const DASHES: [&str; 5] = ["none", "8 4", "3 3", "10 3 2 3", "2 4"];

#[derive(Clone, Copy)]
struct Sample {
    observed: DateTime,
    forecast: DateTime,
    achieved: bool,
}

struct Line {
    label: String,
    /// Missing data leave a gap between segments.
    points: Vec<Option<Sample>>,
}

impl Line {
    fn end(&self) -> Option<Sample> {
        self.points.iter().rev().find_map(|point| *point)
    }
}

fn sample(point: &Point, forecast: Option<&str>, achieved: bool) -> Option<Sample> {
    Some(Sample {
        observed: point.data_date.as_deref()?.parse().ok()?,
        forecast: forecast?.parse().ok()?,
        achieved,
    })
}

fn lines(project: &ProjectTrend) -> Vec<Line> {
    let mut lines = vec![Line {
        label: "Project finish".to_owned(),
        points: project
            .points
            .iter()
            .map(|point| sample(point, point.finish.as_deref(), false))
            .collect(),
    }];
    let Some(first) = project.points.first() else {
        return lines;
    };
    for (index, milestone) in first.milestones.iter().enumerate() {
        let mut name = None;
        let mut points = Vec::new();
        for point in &project.points {
            let reading = &point.milestones[index];
            let at = sample(point, reading.date.as_deref(), reading.achieved);
            if at.is_some() {
                name = reading.name.as_deref();
            }
            points.push(at);
            if reading.achieved {
                break;
            }
        }
        let label = match name.filter(|name| !name.is_empty() && *name != milestone.code) {
            Some(name) => format!("{} · {name}", milestone.code),
            None => milestone.code.clone(),
        };
        lines.push(Line { label, points });
    }
    lines.retain(|line| line.end().is_some());
    lines
}

struct Axis {
    min: DateTime,
    max: DateTime,
}

impl Axis {
    fn from_dates(dates: impl Iterator<Item = DateTime>) -> Option<Self> {
        let mut dates = dates.peekable();
        let first = *dates.peek()?;
        let (min, max) = dates.fold((first, first), |(min, max), date| {
            (min.min(date), max.max(date))
        });
        Some(Self { min, max })
    }

    fn span(&self) -> i64 {
        self.max.minutes_since(self.min).get()
    }

    fn position(&self, date: DateTime, first: i64, last: i64) -> i64 {
        if self.min == self.max {
            return i64::midpoint(first, last);
        }
        first + date.minutes_since(self.min).get() * (last - first) / self.span()
    }

    fn ticks(&self) -> impl Iterator<Item = DateTime> + '_ {
        // Coarse labels leave room for dates and times even on a short range.
        let divisions = self.span().clamp(0, 4);
        (0..=divisions).filter_map(move |i| {
            self.min
                .checked_add(Minutes::new(self.span() * i / divisions.max(1)))
        })
    }
}

struct Plot {
    x: Axis,
    y: Axis,
    bottom: i64,
}

impl Plot {
    fn at(&self, sample: Sample) -> (i64, i64) {
        (
            self.x.position(sample.observed, LEFT, RIGHT),
            self.y.position(sample.forecast, self.bottom, TOP),
        )
    }

    fn axes(&self, out: &mut String) {
        let _ = writeln!(
            out,
            "<path d=\"M{LEFT},{TOP}V{}H{RIGHT}\" fill=\"none\" stroke=\"#333\"/>",
            self.bottom
        );
        for tick in self.x.ticks() {
            let x = self.x.position(tick, LEFT, RIGHT);
            let y = self.bottom;
            let _ = writeln!(
                out,
                "<path d=\"M{x},{y}v5\" stroke=\"#333\"/><text x=\"{x}\" y=\"{}\" text-anchor=\"middle\">{tick}</text>",
                y + 20
            );
        }
        for tick in self.y.ticks() {
            let y = self.y.position(tick, self.bottom, TOP);
            let _ = writeln!(
                out,
                "<path d=\"M{LEFT},{y}h-5\" stroke=\"#333\"/><text x=\"{}\" y=\"{}\" text-anchor=\"end\">{tick}</text>",
                LEFT - 10,
                y + 4
            );
        }
        let _ = writeln!(
            out,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">Data date</text>",
            i64::midpoint(LEFT, RIGHT),
            self.bottom + 47
        );
        let _ = writeln!(
            out,
            "<text transform=\"translate(18 {}) rotate(-90)\" text-anchor=\"middle\">Forecast date</text>",
            i64::midpoint(TOP, self.bottom)
        );
    }

    fn line(&self, out: &mut String, line: &Line, number: usize) {
        let mut path = String::new();
        let mut drawing = false;
        for point in &line.points {
            let Some(point) = point else {
                drawing = false;
                continue;
            };
            let (x, y) = self.at(*point);
            let command = if drawing { 'L' } else { 'M' };
            let _ = write!(path, "{command}{x},{y}");
            drawing = true;
        }
        let dash = DASHES[number % DASHES.len()];
        let _ = writeln!(
            out,
            "<path d=\"{path}\" fill=\"none\" stroke=\"#222\" stroke-width=\"2\" stroke-dasharray=\"{dash}\"/>"
        );
        for point in line.points.iter().flatten() {
            let (x, y) = self.at(*point);
            if point.achieved {
                let _ = writeln!(
                    out,
                    "<circle cx=\"{x}\" cy=\"{y}\" r=\"5\" fill=\"#222\" class=\"achieved\"><title>Achieved {}</title></circle>",
                    point.forecast
                );
            } else {
                let _ = writeln!(
                    out,
                    "<circle cx=\"{x}\" cy=\"{y}\" r=\"2\" fill=\"white\" stroke=\"#222\"/>"
                );
            }
        }
    }

    fn labels(&self, out: &mut String, lines: &[Line]) {
        let mut labels: Vec<_> = lines
            .iter()
            .filter_map(|line| {
                let end = line.end()?;
                let (x, y) = self.at(end);
                Some((x, y, &line.label))
            })
            .collect();
        labels.sort_by_key(|&(_, y, _)| y);
        let count = i64::try_from(labels.len()).unwrap_or_default();
        let mut above = TOP - LABEL_SPACE;
        for (index, (x, y, text)) in (1..=count).zip(labels) {
            let label_y = y
                .min(self.bottom - (count - index) * LABEL_SPACE)
                .max(above + LABEL_SPACE);
            above = label_y;
            let _ = writeln!(
                out,
                "<path d=\"M{x},{y}H{}L{},{label_y}\" fill=\"none\" stroke=\"#888\" stroke-dasharray=\"1 3\"/><text x=\"{}\" y=\"{}\">{}</text>",
                RIGHT + 8,
                RIGHT + 24,
                RIGHT + 28,
                label_y + 4,
                escape_html(text)
            );
        }
    }
}

pub(super) fn render(project: &ProjectTrend) -> Option<String> {
    let lines = lines(project);
    if !lines
        .iter()
        .any(|line| line.points.iter().flatten().count() >= 2)
    {
        return None;
    }
    let x = Axis::from_dates(
        project
            .points
            .iter()
            .filter_map(|point| point.data_date.as_deref()?.parse().ok()),
    )?;
    let y = Axis::from_dates(
        lines
            .iter()
            .flat_map(|line| line.points.iter().flatten().map(|sample| sample.forecast)),
    )?;
    let count = i64::try_from(lines.len()).ok()?;
    let longest = i64::try_from(lines.iter().map(|line| line.label.chars().count()).max()?).ok()?;
    let plot = Plot {
        x,
        y,
        bottom: 285.max(TOP + (count - 1) * LABEL_SPACE),
    };
    let width = (RIGHT + 42 + longest * 8).max(880);
    let height = plot.bottom + 60;
    let title = escape_html(&project.code);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" role=\"img\" style=\"display:block;width:100%;max-width:{width}px;font-size:12px;color:#222\">\n<title>Finish and milestone trend for {title}</title>\n"
    );
    plot.axes(&mut out);
    for (index, line) in lines.iter().enumerate() {
        plot.line(&mut out, line, index);
    }
    plot.labels(&mut out, &lines);
    out.push_str("</svg>\n");
    Some(out)
}
