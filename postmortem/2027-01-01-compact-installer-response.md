# Release selection depended on JSON formatting

The piped Unix installer selected the last quoted value on the first line
containing `tag_name`. In a compact response with a release named `v9.9.9`,
that name displaced the actual tag. A normal descriptive name could also
prevent installation. This was reproduced with a fixture, without evidence
of a wrong public installation.

The resolver now scans quoted strings and structural punctuation in GitHub's
response, considering only the top-level tag field. It rejects duplicate
fields and still checks version syntax and exact pins before downloading.
This is a field extractor for the GitHub API, not a general JSON validator.

Exercise both compact and indented responses, including escaped release
notes, nested fields and numeric IDs. PowerShell already reads the property
from the deserialized response.
