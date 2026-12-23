import csv
import io
import json
import zipfile
from datetime import datetime
from typing import Any

from sqlalchemy import Engine
from sqlmodel import SQLModel

from app.db import models  # noqa: F401

_FORMULA = ("=", "+", "-", "@", "\t", "\r", "\n", "＝", "＋", "－", "＠")

Tables = dict[str, tuple[list[str], list[dict[str, Any]]]]


def read_tables(engine: Engine) -> Tables:
    with engine.connect() as connection:
        return {
            table.name: (
                [column.name for column in table.columns],
                [dict(row) for row in connection.execute(table.select()).mappings()],
            )
            for table in SQLModel.metadata.sorted_tables
        }


def _plain(value: Any) -> str:
    if isinstance(value, datetime):
        return value.isoformat()
    raise TypeError(f"cannot export {type(value)}")


def to_json(tables: Tables) -> bytes:
    data = {name: rows for name, (_, rows) in tables.items()}
    return json.dumps(data, ensure_ascii=False, default=_plain).encode()


def safe_cell(value: Any) -> Any:
    if isinstance(value, str) and value.startswith(_FORMULA):
        return "'" + value
    return value


def _cell(value: Any) -> Any:
    if isinstance(value, datetime):
        return value.isoformat()
    if isinstance(value, dict | list):
        return json.dumps(value, ensure_ascii=False)
    return safe_cell(value)


def to_csv_zip(tables: Tables) -> bytes:
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, (columns, rows) in tables.items():
            text = io.StringIO(newline="")
            writer = csv.writer(text)
            writer.writerow(columns)
            writer.writerows([_cell(row[c]) for c in columns] for row in rows)
            archive.writestr(f"{name}.csv", text.getvalue().encode("utf-8-sig"))
    return out.getvalue()
