from typing import Literal

from fastapi import APIRouter, Request, Response

from app.export import read_tables, to_csv_zip, to_json

router = APIRouter(prefix="/api")


@router.get("/export", response_class=Response)
def export(request: Request, format: Literal["json", "csv"] = "json") -> Response:
    tables = read_tables(request.app.state.get_engine())
    if format == "json":
        body, kind, name = to_json(tables), "application/json", "kabtak-export.json"
    else:
        body, kind, name = to_csv_zip(tables), "application/zip", "kabtak-export-csv.zip"
    return Response(
        body, media_type=kind, headers={"Content-Disposition": f'attachment; filename="{name}"'}
    )
