use csv::ReaderBuilder;
use ordered_float::OrderedFloat;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};
/*

In order to run this you have to install cargo and rust. Then you can run the following command in the terminal:
cargo run --release. cargo run --release will compile the code and run it. The --release flag is used to enable optimizations for better performance.   
Cargo.toml file is used to manage the dependencies of the project. It contains the metadata and dependencies of the project. The dependencies are listed under the [dependencies] section. The csv crate is used to read and write CSV files. The ordered_float crate is used to compare floating point numbers. The std::collections module provides data structures such as HashMap, HashSet, and BinaryHeap. The std::fs module provides functions for working with the file system. The std::io module provides functions for input and output. The std::path module provides functions for working with file paths. The std::time module provides functions for measuring time.

*/
const CSV_INPUT_FILE_PATH: &str = "example.csv";
const TIME_TABLES_TARGET_LENGTH: usize = 10;
const MAX_NUMBER_FINAL_TIME_TABLES: usize = 100;
const OUTPUT_FILE_PATH: &str = "best_time_tables.md";
const SECONDS_BETWEEN_TERMINAL_PRINTS: Duration = Duration::from_secs(1);
const SECONDS_BETWEEN_SAVES_TO_FILE: Duration = Duration::from_secs(120);
const MAXIMUM_TIME_TABLES_FOR_MEMORY_SAFETY: usize = 1_000_000;
const IGNORE_FIRST_CSV_COLUMN: bool = true;

type WorkshopIndex = usize;
type TimeSlot = Vec<WorkshopIndex>;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Score(OrderedFloat<f64>);

impl Score {
    fn new(value: f64) -> Self {
        Score(OrderedFloat(value))
    }

    fn into_inner(self) -> f64 {
        self.0.into_inner()
    }
}

impl std::fmt::Display for Score {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:.2}", self.0)
    }
}

#[derive(Clone, Eq, PartialEq)]
struct TimeTableState {
    upper_bound: Score,
    score: Score,
    time_table: Vec<TimeSlot>,
    expansions: Vec<(Score, TimeSlot)>,
}

impl Ord for TimeTableState {
    fn cmp(&self, other: &Self) -> Ordering {
        self.upper_bound
            .cmp(&other.upper_bound)
            .then(self.score.cmp(&other.score))
            .then(self.time_table.cmp(&other.time_table))
            .then(self.expansions.cmp(&other.expansions))
    }
}

impl PartialOrd for TimeTableState {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn main() {
    if let Err(err) = get_time_tables(Path::new(CSV_INPUT_FILE_PATH)) {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

fn get_time_tables(csv_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let (preferences, workshop_names) = read_csv_file(csv_path)?;
    let time_slots = get_time_slots(&preferences);
    println!("Generating Time Tables...");
    let compatible_time_slots = get_compatible_time_slots(&time_slots);

    let initial_expansions = time_slots.clone();
    let mut time_tables = BinaryHeap::new();
    time_tables.push(TimeTableState {
        upper_bound: Score::new(0.0),
        score: Score::new(0.0),
        time_table: Vec::new(),
        expansions: initial_expansions,
    });

    let mut finished_time_tables: Vec<(Score, Vec<TimeSlot>)> = Vec::new();
    let mut lowest_final_score = Score::new(-1.0);
    let mut checked_time_tables_count = 1usize;
    let mut time_at_last_print = Instant::now();
    let mut time_at_last_save = Instant::now();

    while let Some(state) = time_tables.pop() {
        if time_tables.len() > MAXIMUM_TIME_TABLES_FOR_MEMORY_SAFETY {
            let mut states: Vec<_> = time_tables.drain().collect();
            states.sort_by(|a, b| b.cmp(a));
            let truncate_to = MAXIMUM_TIME_TABLES_FOR_MEMORY_SAFETY / 10;
            states.truncate(truncate_to);
            time_tables = BinaryHeap::from(states);
        }

        let score_upper_bound = state.upper_bound.into_inner();
        let score = state.score.into_inner();
        let mut time_table = state.time_table;
        let mut expansions = state.expansions;
        checked_time_tables_count += 1;

        if time_table.len() + expansions.len() < TIME_TABLES_TARGET_LENGTH {
            continue;
        }

        if score_upper_bound <= lowest_final_score.into_inner() {
            continue;
        }

        let (new_time_slot_score, new_time_slot) = match expansions.pop() {
            Some(pair) => pair,
            None => continue,
        };

        let missing_time_slots_count = TIME_TABLES_TARGET_LENGTH - time_table.len();
        let score_upper_bound = score
            + sum_last_scores(&expansions, missing_time_slots_count).into_inner();

        time_tables.push(TimeTableState {
            upper_bound: Score::new(score_upper_bound),
            score: Score::new(score),
            time_table: time_table.clone(),
            expansions: expansions.clone(),
        });

        time_table.push(new_time_slot.clone());
        let new_score = score + new_time_slot_score.into_inner();

        if time_table.len() == TIME_TABLES_TARGET_LENGTH {
            finished_time_tables.push((Score::new(new_score), time_table));
            if finished_time_tables.len() > MAX_NUMBER_FINAL_TIME_TABLES {
                finished_time_tables.sort_by(|a, b| a.0.cmp(&b.0));
                finished_time_tables.remove(0);
                lowest_final_score = finished_time_tables[0].0;
            }
            continue;
        }

        let compatible = &compatible_time_slots[&new_time_slot];
        let new_expansions: Vec<_> = expansions
            .into_iter()
            .filter(|(_, slot)| compatible.contains(slot))
            .collect();

        let new_missing_time_slots_count = TIME_TABLES_TARGET_LENGTH - time_table.len();
        let new_score_upper_bound = new_score
            + sum_last_scores(&new_expansions, new_missing_time_slots_count).into_inner();

        time_tables.push(TimeTableState {
            upper_bound: Score::new(new_score_upper_bound),
            score: Score::new(new_score),
            time_table,
            expansions: new_expansions,
        });

        if time_at_last_print.elapsed() >= SECONDS_BETWEEN_TERMINAL_PRINTS {
            time_at_last_print = Instant::now();
            let biggest_length = time_tables
                .iter()
                .map(|state| state.time_table.len())
                .max()
                .unwrap_or(0);
            println!(
                "Checked {checked_time_tables_count} time tables, {} time tables with target length were found, {} can be expanded, the longest contains {biggest_length} time slots.",
                finished_time_tables.len(),
                time_tables.len(),
            );
        }

        if time_at_last_save.elapsed() >= SECONDS_BETWEEN_SAVES_TO_FILE {
            time_at_last_save = Instant::now();
            if !finished_time_tables.is_empty() {
                save_time_tables_to_file(&workshop_names, &finished_time_tables)?;
            }
        }
    }

    save_time_tables_to_file(&workshop_names, &finished_time_tables)?;
    Ok(())
}

fn read_csv_file(csv_path: &Path) -> Result<(Vec<Vec<f64>>, Vec<String>), Box<dyn std::error::Error>> {
    let mut reader = ReaderBuilder::new().has_headers(true).from_path(csv_path)?;
    let headers = reader.headers()?.clone();
    let skip_offset = if IGNORE_FIRST_CSV_COLUMN { 1 } else { 0 };

    if headers.len() < skip_offset {
        return Err("CSV input does not contain enough columns".into());
    }

    let workshop_names: Vec<String> = headers
        .iter()
        .skip(skip_offset)
        .map(|name| name.to_string())
        .collect();

    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record?;
        let row: Vec<f64> = record
            .iter()
            .skip(skip_offset)
            .map(|field| field.trim().parse().unwrap_or(0.0))
            .collect();

        if row.len() != workshop_names.len() {
            return Err(format!(
                "row contains {} values but expected {}",
                row.len(),
                workshop_names.len()
            )
            .into());
        }
        rows.push(row);
    }

    for row in rows.iter_mut() {
        let row_sum: f64 = row.iter().sum();
        if row_sum != 0.0 {
            for value in row.iter_mut() {
                *value /= row_sum;
            }
        }
    }

    let column_count = workshop_names.len();
    let mut column_sums = vec![0.0; column_count];
    for row in &rows {
        for (index, &value) in row.iter().enumerate() {
            column_sums[index] += value;
        }
    }

    let mut sorted_indices: Vec<usize> = (0..column_count).collect();
    sorted_indices.sort_by(|a, b| {
        column_sums[*a]
            .partial_cmp(&column_sums[*b])
            .unwrap_or(Ordering::Equal)
    });

    let sorted_rows: Vec<Vec<f64>> = rows
        .into_iter()
        .map(|row| sorted_indices.iter().map(|&i| row[i]).collect())
        .collect();
    let sorted_workshop_names: Vec<String> = sorted_indices
        .into_iter()
        .map(|index| workshop_names[index].clone())
        .collect();

    Ok((sorted_rows, sorted_workshop_names))
}

fn get_time_slots(preferences: &[Vec<f64>]) -> Vec<(Score, TimeSlot)> {
    let workshops_total_count = preferences
        .first()
        .map(|row| row.len())
        .unwrap_or(0);
    println!(
        "Generating feasible time slots from {workshops_total_count} workshops..."
    );

    let mut time_slots = vec![TimeSlot::new()];
    let mut scores: HashMap<TimeSlot, f64> = HashMap::new();
    scores.insert(TimeSlot::new(), 0.0);

    for new_workshop_index in 0..workshops_total_count {
        let current_length = time_slots.len();
        for time_slot_index in 0..current_length {
            let mut new_time_slot = time_slots[time_slot_index].clone();
            new_time_slot.push(new_workshop_index);

            let new_score = *scores.entry(new_time_slot.clone()).or_insert_with(|| {
                get_time_slot_score(preferences, &new_time_slot)
            });

            let mut is_pareto_optimal = true;
            for subset_length in 1..new_time_slot.len() {
                let mut subset = TimeSlot::new();
                let mut combinations = Vec::new();
                generate_combinations(
                    &new_time_slot,
                    subset_length,
                    &mut subset,
                    &mut combinations,
                );
                for candidate in combinations {
                    let subset_score = *scores.entry(candidate.clone()).or_insert_with(|| {
                        get_time_slot_score(preferences, &candidate)
                    });
                    if subset_score >= new_score {
                        is_pareto_optimal = false;
                        break;
                    }
                }
                if !is_pareto_optimal {
                    break;
                }
            }

            if is_pareto_optimal {
                time_slots.push(new_time_slot);
            }
        }
    }

    time_slots.retain(|slot| !slot.is_empty());
    let mut scored_slots: Vec<(Score, TimeSlot)> = time_slots
        .into_iter()
        .map(|slot| (Score::new(*scores.get(&slot).unwrap()), slot))
        .collect();
    scored_slots.sort_by(|a, b| a.0.cmp(&b.0));
    println!("Generated {count} time slots.", count = scored_slots.len());
    scored_slots
}

fn generate_combinations(
    source: &[WorkshopIndex],
    k: usize,
    current: &mut TimeSlot,
    output: &mut Vec<TimeSlot>,
) {
    if current.len() == k {
        output.push(current.clone());
        return;
    }

    let start = current.last().map(|last| {
        source
            .iter()
            .position(|item| item == last)
            .map(|pos| pos + 1)
            .unwrap_or(0)
    }).unwrap_or(0);

    for index in start..source.len() {
        current.push(source[index]);
        generate_combinations(source, k, current, output);
        current.pop();
    }
}

fn get_compatible_time_slots(
    time_slots: &[(Score, TimeSlot)],
) -> HashMap<TimeSlot, HashSet<TimeSlot>> {
    let mut compatible_map: HashMap<TimeSlot, HashSet<TimeSlot>> = HashMap::new();
    let all_slots = time_slots
        .iter()
        .map(|(_, slot)| slot.clone())
        .collect::<HashSet<_>>();
    compatible_map.insert(TimeSlot::new(), all_slots.clone());

    let mut checked: Vec<TimeSlot> = Vec::new();
    for (_, time_slot) in time_slots {
        let compatible = checked
            .iter()
            .filter(|other| are_disjoint(time_slot, other))
            .cloned()
            .collect::<HashSet<_>>();
        compatible_map.insert(time_slot.clone(), compatible);
        checked.push(time_slot.clone());
    }
    compatible_map
}

fn are_disjoint(a: &[WorkshopIndex], b: &[WorkshopIndex]) -> bool {
    let mut a_index = 0;
    let mut b_index = 0;

    while a_index < a.len() && b_index < b.len() {
        if a[a_index] == b[b_index] {
            return false;
        }
        if a[a_index] < b[b_index] {
            a_index += 1;
        } else {
            b_index += 1;
        }
    }
    true
}

fn get_time_slot_score(preferences: &[Vec<f64>], workshop_indices: &[WorkshopIndex]) -> f64 {
    if workshop_indices.is_empty() {
        return 0.0;
    }

    let mut score = 0.0;
    for row in preferences {
        let mut covered_count = 0;
        let mut covered_sum = 0.0;
        for &index in workshop_indices {
            let value = row[index];
            if value != 0.0 {
                covered_sum += value;
                covered_count += 1;
            }
        }
        if covered_count == 1 {
            score += covered_sum;
        }
    }
    score
}

fn sum_last_scores(expansions: &[(Score, TimeSlot)], count: usize) -> Score {
    let start = expansions.len().saturating_sub(count);
    let total: f64 = expansions
        .iter()
        .skip(start)
        .map(|(score, _)| score.into_inner())
        .sum();
    Score::new(total)
}

fn save_time_tables_to_file(
    workshop_names: &[String],
    time_tables: &[(Score, Vec<TimeSlot>)],
) -> Result<(), Box<dyn std::error::Error>> {
    let mut output_file = File::create(OUTPUT_FILE_PATH)?;
    writeln!(output_file, "# Best Time Tables")?;

    let mut sorted_results = time_tables.to_vec();
    sorted_results.sort_by(|a, b| b.0.cmp(&a.0));

    for (score, time_table) in sorted_results {
        writeln!(
            output_file,
            "\n\nScore {score:.2} Length {}:",
            time_table.len()
        )?;
        for time_slot in time_table {
            let workshops = time_slot
                .iter()
                .map(|&index| &workshop_names[index])
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(output_file, "  {workshops}")?;
        }
    }
    println!(
        "Saved {} time tables to file {OUTPUT_FILE_PATH}.",
        time_tables.len()
    );
    Ok(())
}
