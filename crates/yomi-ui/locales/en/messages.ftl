# Texts of diagnostics and errors (feature `messages`).

std-error-ui-duplicate_id = two parts of the tree given to { $command } have the id "{ $id }"
std-error-ui-invalid_columns = the { $arg } of ui::{ $part } given to { $command } must be 1 or more, but it is { $value }
std-error-ui-invalid_date = the { $arg } of ui::{ $part } given to { $command } is not a date: { $value }
std-error-ui-invalid_index = { $arg } of ui::{ $part } given to { $command } is not the index of one of its options ({ $value })
std-error-ui-invalid_weekdays = the { $arg } of ui::{ $part } given to { $command } must have 7 names, but there are { $value }
std-error-ui-invalid_zoom = the { $arg } of ui::{ $part } given to { $command } must be greater than 0, but it is { $value }
std-error-ui-misplaced_link = in the tree given to { $command }, the ui::link from "{ $from }" to "{ $to }" is not a child of a ui::graph
std-error-ui-negative_size = the { $arg } of ui::{ $part } given to { $command } must be 0 or more, but it is { $value }
std-error-ui-not_finite = the { $arg } of ui::{ $part } given to { $command } must be a finite number, but it is { $value }
std-error-ui-nothing_shown = nothing waits at ui::show or ui::frame to answer
std-error-ui-out_of_unit_range = the { $arg } of ui::{ $part } given to { $command } must be between 0.0 and 1.0, but it is { $value }
std-error-ui-range_reversed = the { $arg } of ui::{ $part } given to { $command } is greater than its max: { $value }
std-error-ui-reserved_key = the keys of ui::canvas given to { $command } cannot have "{ $key }", which leads out of the canvas
std-error-ui-unknown_anchor = the tree given to { $command } has no part with the id "{ $id }", which a ui::popover is next to
std-error-ui-unknown_id = no part that { $command } shows can answer with the id "{ $id }"
std-error-ui-unknown_link = in the tree given to { $command }, the ui::graph has no child with the id "{ $id }", which a ui::link of it goes to or from
