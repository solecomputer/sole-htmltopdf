use super::contracts::Row;
use crate::contracts::Error;
use crate::layout::contracts::Sink;

pub(crate) fn declared_content_bottom(
    declared: Option<f32>,
    box_sizing: crate::contracts::BoxSizing,
    content_top: f32,
    vertical_inset: f32,
) -> Option<f32> {
    declared.map(|declared| {
        let content = match box_sizing {
            crate::contracts::BoxSizing::ContentBox => declared,
            crate::contracts::BoxSizing::BorderBox => (declared - vertical_inset).max(0.0),
        };
        content_top + content
    })
}

pub(crate) fn row_minimums_for<M>(
    rows: &[Row],
    measure: M,
    down: f32,
    content: Option<f32>,
    strays: f32,
    sink: &Sink<'_>,
) -> Result<Vec<f32>, Error>
where
    M: Fn(&Row) -> Result<f32, Error>,
{
    let Some(content) = content.filter(|_| !sink.measuring) else {
        return Ok(vec![0.0; rows.len()]);
    };
    let naturals = rows
        .iter()
        .map(&measure)
        .collect::<Result<Vec<f32>, Error>>()?;

    let gaps = down * row_count(rows.len() + 1);
    let deficit = content - strays - gaps - naturals.iter().sum::<f32>();
    Ok(row_minimums(&naturals, deficit, sink.usable.get()))
}

fn row_count(rows: usize) -> f32 {
    let mut count = 0.0_f32;
    for _ in 0..rows {
        count += 1.0;
    }
    count
}

fn row_minimums(naturals: &[f32], deficit: f32, band: f32) -> Vec<f32> {
    if deficit <= 0.0 {
        return naturals.to_vec();
    }
    let total: f32 = naturals.iter().sum();
    let count = row_count(naturals.len());
    let last = naturals.len().saturating_sub(1);
    let mut remaining = deficit;
    let mut minimums = Vec::with_capacity(naturals.len());
    for (position, natural) in naturals.iter().enumerate() {
        let share = if position == last {
            remaining
        } else if total > 0.0 {
            deficit * natural / total
        } else {
            deficit / count
        };
        remaining -= share;
        minimums.push((natural + share).min(band).max(*natural));
    }
    minimums
}
